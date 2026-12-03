//! # 权限点总表快照
//!
//! `adm_perm` 是「主体 + 操作」的权限表，HTTP 路径在 `adm_perm_urn` 子表里，
//! 一条权限可以挂多条 URN，URN 全局唯一（1:1 权限）。接口级授权要回答两个问题：
//!
//! 1. 这条请求的路径**是不是**受控接口？——查总表有没有这个 URN；
//! 2. 用户是否持有这个 URN 对应的权限，且权限与 URN 都启用？——按 id 查。
//!
//! 所以快照同时保留「URN → 权限 id」与「权限 id → 权限信息」两份索引。
//!
//! ## 刷新机制
//!
//! 与选项表缓存（[`super::adm_option_cache_utils`]）同一套：启动同步加载一次、
//! 按 `[adm] option-refresh-ms` 周期重建，收敛其它节点的改动。`adm_perm` 本身
//! 只在管理员维护权限点时才变，晚一分钟生效没有业务影响；**角色 ↔ 权限的绑定
//! 不在这里**，那是每个请求实时查的，改完立刻生效。
//!
//! 查库失败时保留旧快照：拿空表覆盖等于在 `enforce` 模式下把全部接口放开。

use crate::mo::{adm_perm, adm_perm_urn};
use arc_swap::ArcSwapOption;
use robotech::db::get_db_conn;
use sea_orm::{EntityTrait, QueryOrder};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tracing::{error, info};

/// 一条权限点
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermInfo {
    pub id: i64,
    pub subject: String,
    pub op_type_code: String,
    pub name: String,
    pub enabled: bool,
    /// 启用中的 URN 列表
    pub urns: Vec<String>,
}

impl PermInfo {
    /// 日志/展示用的「对{主体}执行{操作}」。
    pub fn action_label(&self) -> String {
        format!(
            "对{}执行{}",
            self.subject,
            operation_name(&self.op_type_code)
        )
    }
}

/// 操作类型编码 → 中文动作名
pub fn operation_name(code: &str) -> &'static str {
    match code {
        "query" => "查询",
        "add" => "新增",
        "modify" => "修改",
        "del" => "删除",
        "reorder" => "排序",
        "sync" => "同步",
        "reset_password" => "重置口令",
        "unlock" => "解锁",
        "import" => "导入",
        "export" => "导出",
        _ => "操作",
    }
}

/// 权限点总表快照：URN → 权限 id + 权限 id → 权限信息
#[derive(Debug, Default, Clone)]
pub struct PermRegistry {
    by_urn: HashMap<String, i64>,
    /// `urn -> enabled`：停用的 URN 仍算「受控路径」，但不参与授权。
    urn_enabled: HashMap<String, bool>,
    by_id: HashMap<i64, PermInfo>,
}

impl PermRegistry {
    /// 用数据库行构造快照
    pub fn from_rows(
        rows: impl IntoIterator<Item = adm_perm::Model>,
        urns: impl IntoIterator<Item = adm_perm_urn::Model>,
    ) -> Self {
        let mut registry = Self::default();
        for row in rows {
            registry.by_id.insert(
                row.id,
                PermInfo {
                    id: row.id,
                    subject: row.subject,
                    op_type_code: row.op_type_code,
                    name: row.name,
                    enabled: row.enabled,
                    urns: Vec::new(),
                },
            );
        }
        for row in urns {
            let Some(perm) = registry.by_id.get_mut(&row.perm_id) else {
                continue;
            };
            // 停用的 URN 仍然要进入「受控路径」索引：否则把某条 URN 停用后，
            // 该路径会因为查不到权限而变成 Uncontrolled，等于对所有人放行。
            registry.by_urn.insert(row.urn.clone(), row.perm_id);
            registry
                .urn_enabled
                .insert(row.urn.clone(), row.enabled);
            if row.enabled && !perm.urns.contains(&row.urn) {
                perm.urns.push(row.urn);
            }
        }
        registry
    }

    /// 权限条数
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    /// 是否为空
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// 按 URN 查权限 id；`None` 表示这条路径不受控
    pub fn by_urn(&self, urn: &str) -> Option<i64> {
        self.by_urn.get(urn).copied()
    }

    /// 按 id 查
    pub fn by_id(&self, id: i64) -> Option<&PermInfo> {
        self.by_id.get(&id)
    }

    /// 某条 URN 是否启用；找不到时按启用处理（兼容旧快照）。
    pub fn urn_is_enabled(&self, urn: &str) -> bool {
        self.urn_enabled.get(urn).copied().unwrap_or(true)
    }

    /// 把一组权限 id 展开成启用中的 URN 集合（去重）。
    pub fn urns_of(&self, perm_ids: &HashSet<i64>) -> HashSet<String> {
        perm_ids
            .iter()
            .filter_map(|id| self.by_id.get(id))
            .filter(|perm| perm.enabled)
            .flat_map(|perm| perm.urns.iter().cloned())
            .collect()
    }
}

static PERM_REGISTRY: ArcSwapOption<PermRegistry> = ArcSwapOption::const_empty();

/// 定时刷新任务是否已启动（配置热更新会再次调用 setup，不能重复 spawn）
static REFRESH_TASK_STARTED: AtomicBool = AtomicBool::new(false);

/// # 读取权限点总表快照
///
/// `None` 表示尚未装配；此时没有任何受控接口，等于全放行。
pub fn perm_registry() -> Option<Arc<PermRegistry>> {
    PERM_REGISTRY.load_full()
}

/// # 全量重建权限点总表
pub async fn rebuild_perm_registry() -> anyhow::Result<PermRegistry> {
    let db = get_db_conn()?;
    let rows = adm_perm::Entity::find()
        .order_by_asc(adm_perm::Column::Id)
        .all(db.as_ref())
        .await?;
    let urns = adm_perm_urn::Entity::find()
        .order_by_asc(adm_perm_urn::Column::Id)
        .all(db.as_ref())
        .await?;
    Ok(PermRegistry::from_rows(rows, urns))
}

async fn refresh_inner() {
    match rebuild_perm_registry().await {
        Ok(registry) => {
            info!("adm perm registry refreshed, {} entries", registry.len());
            PERM_REGISTRY.store(Some(Arc::new(registry)));
        }
        Err(e) => error!("refresh adm perm registry failed: {e}"),
    }
}

/// # 装配权限点总表
///
/// 必须排在数据库连接就绪之后。首次启动必须加载成功；`enforce` / `audit` 模式下
/// 加载出一张空表直接报错——空表等于「没有受控接口」，开着授权却全放行，不如不起。
///
/// ## 参数
/// * `changed` - 配置变更信息；`None` 表示首次启动
pub async fn setup_adm_perm_registry(
    changed: &Option<std::collections::HashMap<String, config::Value>>,
) -> anyhow::Result<()> {
    if PERM_REGISTRY.load().is_none() || changed.is_some() {
        let registry = rebuild_perm_registry().await?;
        if registry.is_empty() && crate::config::authz_mode() != crate::config::AuthzMode::Off {
            anyhow::bail!("authz 已开启但 adm_perm 表为空：空表会让授权形同虚设，拒绝启动");
        }
        info!("adm perm registry loaded, {} entries", registry.len());
        PERM_REGISTRY.store(Some(Arc::new(registry)));
    }

    if !REFRESH_TASK_STARTED.swap(true, Ordering::SeqCst) {
        tokio::spawn(async {
            loop {
                let interval_ms = crate::config::get_adm_config()
                    .map(|cfg| cfg.option_refresh_ms)
                    .unwrap_or(60 * 1000)
                    .max(1000);
                tokio::time::sleep(std::time::Duration::from_millis(interval_ms)).await;
                refresh_inner().await;
            }
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perm(id: i64) -> adm_perm::Model {
        adm_perm::Model {
            id,
            subject: format!("主体{id}"),
            op_type_code: "query".to_string(),
            name: format!("权限 {id}"),
            enabled: true,
            ..Default::default()
        }
    }

    fn urn(id: i64, perm_id: i64, urn: &str) -> adm_perm_urn::Model {
        adm_perm_urn::Model {
            id,
            perm_id,
            urn: urn.into(),
            enabled: true,
            ..Default::default()
        }
    }

    #[test]
    fn registry_indexes_urn_to_single_perm_and_back() {
        let registry = PermRegistry::from_rows(
            [perm(1), perm(2)],
            [
                urn(1, 1, "GET:/adm/x"),
                urn(2, 2, "GET:/adm/y"),
                urn(3, 2, "GET:/adm/z"),
            ],
        );
        assert_eq!(registry.len(), 2);
        assert_eq!(registry.by_urn("GET:/adm/x"), Some(1));
        assert_eq!(registry.by_urn("GET:/adm/y"), Some(2));
        assert_eq!(registry.by_urn("GET:/adm/nope"), None);
        assert_eq!(
            registry.by_id(2).map(|p| p.urns.clone()),
            Some(vec!["GET:/adm/y".to_string(), "GET:/adm/z".to_string()])
        );
    }

    #[test]
    fn disabled_urn_still_controls_path_but_is_hidden_from_me() {
        let mut disabled = urn(2, 1, "GET:/adm/x");
        disabled.enabled = false;
        let registry = PermRegistry::from_rows([perm(1)], [disabled]);
        // 路径仍受控，避免停用 URN 后变成所有人可访问。
        assert_eq!(registry.by_urn("GET:/adm/x"), Some(1));
        // 但不进入用户的 URN 列表。
        assert!(registry.by_id(1).unwrap().urns.is_empty());
    }
}
