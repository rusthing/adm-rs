//! # 权限点总表快照
//!
//! `adm_perm` 是「一个接口一行」的权限点表，`urn` 形如 `GET:/adm/app/count`
//! （**服务内路径**，不带 `/adm-rs-svr` 服务前缀）。接口级授权要回答两个问题：
//!
//! 1. 这条请求的路径**是不是**受控接口？——查总表有没有这个 URN；
//! 2. 用户绑定的 `perm_id` 对应哪个 URN、权限点还启用着吗？——按 id 查。
//!
//! 两个方向都要，所以快照是双向索引。
//!
//! ## 刷新机制
//!
//! 与选项表缓存（[`super::adm_option_cache_utils`]）同一套：启动同步加载一次、
//! 按 `[adm] option-refresh-ms` 周期重建，收敛其它节点的改动。`adm_perm` 本身
//! 只在管理员维护权限点时才变，晚一分钟生效没有业务影响；**角色 ↔ 权限的绑定
//! 不在这里**，那是每个请求实时查的，改完立刻生效。
//!
//! 查库失败时保留旧快照：拿空表覆盖等于在 `enforce` 模式下把全部接口放开。

use crate::mo::adm_perm;
use arc_swap::ArcSwapOption;
use robotech::db::get_db_conn;
use sea_orm::EntityTrait;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tracing::{error, info};

/// 一条权限点
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermInfo {
    pub id: i64,
    pub urn: String,
    pub name: String,
    pub enabled: bool,
}

/// 权限点总表快照：按 URN 与按 id 各一份索引
#[derive(Debug, Default, Clone)]
pub struct PermRegistry {
    by_urn: HashMap<String, PermInfo>,
    by_id: HashMap<i64, PermInfo>,
}

impl PermRegistry {
    /// 用数据库行构造快照
    pub fn from_rows(rows: impl IntoIterator<Item = adm_perm::Model>) -> Self {
        let mut registry = Self::default();
        for row in rows {
            let info = PermInfo {
                id: row.id,
                urn: row.urn,
                name: row.name,
                enabled: row.enabled,
            };
            registry.by_id.insert(info.id, info.clone());
            registry.by_urn.insert(info.urn.clone(), info);
        }
        registry
    }

    /// 条数
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    /// 是否为空
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// 按 URN 查（判断「这条路径是不是受控接口」）
    pub fn by_urn(&self, urn: &str) -> Option<&PermInfo> {
        self.by_urn.get(urn)
    }

    /// 按 id 查（把 `adm_role_perm.perm_id` 翻成 URN）
    pub fn by_id(&self, id: i64) -> Option<&PermInfo> {
        self.by_id.get(&id)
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
    let rows = adm_perm::Entity::find().all(db.as_ref()).await?;
    Ok(PermRegistry::from_rows(rows))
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

    fn row(id: i64, urn: &str, enabled: bool) -> adm_perm::Model {
        adm_perm::Model {
            id,
            name: format!("权限 {id}"),
            urn: urn.into(),
            enabled,
            ..Default::default()
        }
    }

    #[test]
    fn registry_indexes_both_ways() {
        let registry = PermRegistry::from_rows([
            row(1, "GET:/adm/app/count", true),
            row(2, "DELETE:/adm/org/{id}", false),
        ]);
        assert_eq!(registry.len(), 2);
        assert_eq!(registry.by_urn("GET:/adm/app/count").map(|p| p.id), Some(1));
        assert_eq!(registry.by_urn("GET:/adm/app/nope"), None);
        let by_id = registry.by_id(2).expect("by id");
        assert_eq!(by_id.urn, "DELETE:/adm/org/{id}");
        assert!(!by_id.enabled);
    }

    #[test]
    fn duplicate_urn_keeps_last_row() {
        let registry =
            PermRegistry::from_rows([row(1, "GET:/adm/x", true), row(2, "GET:/adm/x", false)]);
        assert_eq!(registry.len(), 2);
        assert_eq!(registry.by_urn("GET:/adm/x").map(|p| p.id), Some(2));
    }
}
