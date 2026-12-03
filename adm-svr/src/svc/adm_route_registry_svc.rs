//! # 服务路由注册与权限点对账
//!
//! 服务（当前试点是 jobx-svr）在启动或构建期上报自己的真实路由清单，
//! adm 负责把「路由」翻译成「权限点」，并把结果做成网关可加载的快照。
//!
//! ## 规则
//!
//! * 新路由（同一 `svc + method + 路径形状` 没出现过）→ 自动生成权限点，
//!   名称用中文占位、`enabled = false`；权限点 URN 仍是 `METHOD:/服务内路径模板`。
//! * 已存在的同形状路由 → 模板相同就更新 `last_seen`，模板变了只记录
//!   `reported_template` 并标 `pending_confirm`，人工确认前不换权限点。
//! * 本次上报里消失的路由 → 标 `stale`，不删除（保留审计与回滚线索）。
//!
//! 判定在网关执行，本模块只负责事实与快照；服务内不新增任何权限判断。

use crate::mo::{
    adm_perm, adm_perm_group, adm_perm_urn, adm_role, adm_role_perm, adm_role_user,
    adm_route_registry,
};
use robotech::dao::{begin_transaction, commit_transaction, DaoError};
use robotech::db::get_db_conn;
use robotech::svc::SvcError;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseBackend, EntityTrait, QueryFilter, Set,
    Statement,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use wheel_rs::time_utils::now_ms;

/// 网关鉴权模式，配置在网关侧；adm 只回给前端/运维看当前状态。
pub const MODE_OFF: &str = "off";
pub const MODE_AUDIT: &str = "audit";
pub const MODE_ENFORCE: &str = "enforce";

/// 网关快照 schema 版本：`1` = `userPerms` 是「用户 → URN 集合」，路由项不再下发
/// `permId`。同形但缺省该字段的 JSON 是旧的 perm_id 形态，由网关按旧口径兼容。
pub const AUTHZ_SNAPSHOT_SCHEMA_VERSION: u32 = 1;

/// # 路由上报请求
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteReportDto {
    /// 服务编码，例如 `jobx-svr`
    pub svc_code: String,
    /// 服务对自身路由清单计算的版本摘要
    #[serde(default)]
    pub version_hash: String,
    /// 真实路由清单
    pub routes: Vec<RouteTemplateDto>,
}

/// 一条路由模板
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteTemplateDto {
    /// HTTP 方法（大小写不敏感，入库统一大写）
    pub method: String,
    /// axum 注册的服务内路径模板，例如 `/jobx/job/{id}`
    pub template: String,
}

/// # 对账结果
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteReportResult {
    pub svc_code: String,
    /// 新生成权限点的路由数
    pub created: usize,
    /// 已存在且模板未变的路由数
    pub unchanged: usize,
    /// 模板变更、待人工确认的路由数
    pub pending_confirm: usize,
    /// 本次上报里消失、标为 stale 的路由数
    pub stale: usize,
}

/// # 网关快照
///
/// `user_perms` 已经把「用户 → 启用中角色 → 启用中权限点」展开，网关每请求只做一次
/// 集合包含判断，不再查库、不再做多级关联。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteSnapshot {
    /// 快照 schema 版本；网关据此区分 URN 形态与旧的 perm_id 形态。
    pub schema_version: u32,
    pub version: String,
    pub generated_ms: i64,
    pub routes: Vec<RouteSnapshotItem>,
    /// 用户 ID（字符串）→ 启用中的 URN 集合
    pub user_perms: BTreeMap<String, Vec<String>>,
}

/// 快照里的一条路由
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteSnapshotItem {
    pub svc_code: String,
    pub method: String,
    pub template: String,
    pub route_shape: String,
    pub urn: String,
    pub enabled: bool,
    pub state: String,
}

/// # 路由注册服务
pub struct AdmRouteRegistrySvc;

impl AdmRouteRegistrySvc {
    /// # 上报并对账
    ///
    /// 一个服务一次上报完整清单；只有本次清单里的路由会被刷新 `last_seen`，
    /// 其余同 `svc_code` 的旧记录标 `stale`。
    #[allow(clippy::result_large_err)]
    pub async fn report(dto: RouteReportDto) -> Result<RouteReportResult, SvcError> {
        let svc_code = dto.svc_code.trim();
        if svc_code.is_empty() || svc_code.chars().count() > 50 {
            return Err(SvcError::NotFound("svcCode 不能为空且不超过 50 字符".to_string()));
        }
        let mut routes = Vec::with_capacity(dto.routes.len());
        let mut seen = HashSet::new();
        for route in &dto.routes {
            let method = route.method.trim().to_uppercase();
            let template = route.template.trim().to_string();
            validate_route(&method, &template)?;
            if seen.insert((method.clone(), template.clone())) {
                routes.push((method, template));
            }
        }

        let db = get_db_conn()?;
        let tx = begin_transaction(db.as_ref()).await?;
        let now = now_ms() as i64;
        let version_hash = truncate(&dto.version_hash, 64);

        let existing = adm_route_registry::Entity::find()
            .filter(adm_route_registry::Column::SvcCode.eq(svc_code))
            .all(&tx)
            .await
            .map_err(DaoError::parse_db_err)?;
        let mut by_shape: HashMap<(String, String), adm_route_registry::Model> = existing
            .into_iter()
            .map(|row| ((row.method.clone(), row.route_shape.clone()), row))
            .collect();

        let mut created = 0usize;
        let mut unchanged = 0usize;
        let mut pending_confirm = 0usize;

        for (method, template) in &routes {
            let shape = route_shape(template);
            let perm_id = match by_shape.remove(&(method.clone(), shape.clone())) {
                Some(row) => {
                    let same_template = row.path_template == *template;
                    let perm_id = row.perm_id.unwrap_or_default();
                    let mut active: adm_route_registry::ActiveModel = row.into();
                    active.last_seen_ms = Set(now);
                    active.version_hash = Set(version_hash.clone());
                    active.updater_id = Set(0);
                    active.update_ms = Set(now);
                    if same_template {
                        active.state = Set("active".to_string());
                        active.reported_template = Set(None);
                        unchanged += 1;
                    } else {
                        active.state = Set("pending_confirm".to_string());
                        active.reported_template = Set(Some(template.clone()));
                        pending_confirm += 1;
                    }
                    active.update(&tx).await.map_err(DaoError::parse_db_err)?;
                    // 模板变更时仍用旧权限点；确认前不换 URN
                    perm_id
                }
                None => {
                    let perm_id = Self::ensure_perm(&tx, svc_code, method, template, now).await?;
                    let id = Self::next_id()?;
                    let active = adm_route_registry::ActiveModel {
                        id: Set(id),
                        svc_code: Set(svc_code.to_string()),
                        method: Set(method.clone()),
                        route_shape: Set(shape),
                        path_template: Set(template.clone()),
                        reported_template: Set(None),
                        perm_id: Set(Some(perm_id)),
                        state: Set("active".to_string()),
                        version_hash: Set(version_hash.clone()),
                        first_seen_ms: Set(now),
                        last_seen_ms: Set(now),
                        creater_id: Set(0),
                        create_ms: Set(now),
                        updater_id: Set(0),
                        update_ms: Set(now),
                    };
                    active.insert(&tx).await.map_err(DaoError::parse_db_err)?;
                    created += 1;
                    perm_id
                }
            };
            if perm_id == 0 {
                tracing::warn!(svc = svc_code, method, template, "路由对账后没有权限点");
            }
        }

        // 本次没上报的同服务旧记录：标 stale，并让对应 URN 一并失效。
        // 上报是全量清单，不依赖人工清理；停用 URN 也会从快照的用户集合里消失。
        let mut stale = 0usize;
        for (_, row) in by_shape {
            if row.state == "stale" {
                continue;
            }
            let urn = format!("{}:{}", row.method, row.path_template);
            let mut active: adm_route_registry::ActiveModel = row.into();
            active.state = Set("stale".to_string());
            active.updater_id = Set(0);
            active.update_ms = Set(now);
            active.update(&tx).await.map_err(DaoError::parse_db_err)?;
            if let Some(urn_row) = adm_perm_urn::Entity::find()
                .filter(adm_perm_urn::Column::Urn.eq(&urn))
                .one(&tx)
                .await
                .map_err(DaoError::parse_db_err)?
                && urn_row.enabled
            {
                let mut urn_active: adm_perm_urn::ActiveModel = urn_row.into();
                urn_active.enabled = Set(false);
                urn_active.update_ms = Set(now);
                urn_active
                    .update(&tx)
                    .await
                    .map_err(DaoError::parse_db_err)?;
            }
            stale += 1;
        }

        commit_transaction(tx).await?;
        // 推送触发：本次对账可能改了路由/URN，通知网关立即重载；失败靠轮询兜底。
        crate::utils::notify_gateways("路由清单对账");
        Ok(RouteReportResult {
            svc_code: svc_code.to_string(),
            created,
            unchanged,
            pending_confirm,
            stale,
        })
    }

    /// # 生成网关快照
    ///
    /// 只返回「事实」：路由 → 权限点，以及用户 → 启用中权限点。
    /// 是否拦截由网关按自己的 `off / audit / enforce` 模式决定。
    #[allow(clippy::result_large_err)]
    pub async fn snapshot() -> Result<RouteSnapshot, SvcError> {
        let db = get_db_conn()?;
        let now = now_ms() as i64;

        let perms = adm_perm::Entity::find()
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let perm_map: HashMap<i64, &adm_perm::Model> =
            perms.iter().map(|perm| (perm.id, perm)).collect();

        let roles = adm_role::Entity::find()
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let enabled_roles: HashSet<i64> = roles
            .into_iter()
            .filter(|role| role.enabled)
            .map(|role| role.id)
            .collect();

        let role_perms = adm_role_perm::Entity::find()
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let mut role_to_perms: HashMap<i64, HashSet<i64>> = HashMap::new();
        for link in role_perms {
            if !enabled_roles.contains(&link.role_id) {
                continue;
            }
            let Some(perm) = perm_map.get(&link.perm_id) else {
                continue;
            };
            if perm.enabled {
                role_to_perms
                    .entry(link.role_id)
                    .or_default()
                    .insert(link.perm_id);
            }
        }

        // URN 是网关判权的唯一依据：先按权限点把启用中的 URN 归组，
        // 再把「用户 → 角色 → 权限点」展开成「用户 → URN 集合」。
        let urn_rows = adm_perm_urn::Entity::find()
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let mut perm_urns: HashMap<i64, Vec<String>> = HashMap::new();
        for row in urn_rows {
            if !row.enabled {
                continue;
            }
            perm_urns.entry(row.perm_id).or_default().push(row.urn);
        }

        let role_users = adm_role_user::Entity::find()
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let mut user_urns: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for link in role_users {
            if !enabled_roles.contains(&link.role_id) {
                continue;
            }
            let Some(perms) = role_to_perms.get(&link.role_id) else {
                continue;
            };
            let entry = user_urns.entry(link.user_id.to_string()).or_default();
            for perm_id in perms {
                if let Some(urns) = perm_urns.get(perm_id) {
                    entry.extend(urns.iter().cloned());
                }
            }
        }
        let user_perms = user_urns
            .into_iter()
            .map(|(user, urns)| (user, urns.into_iter().collect()))
            .collect();

        let registry = adm_route_registry::Entity::find()
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let mut routes = Vec::with_capacity(registry.len());
        for row in registry {
            // 服务已删除的路由不再下发；网关只对现存路由做判定。
            if row.state == "stale" {
                continue;
            }
            let Some(perm_id) = row.perm_id else {
                continue;
            };
            // 停用的权限点不下发：快照里不存在，网关就查不出来（停用等于查不出来）。
            let Some(perm) = perm_map.get(&perm_id) else {
                continue;
            };
            if !perm.enabled {
                continue;
            }
            let urn = format!("{}:{}", row.method, row.path_template);
            routes.push(RouteSnapshotItem {
                svc_code: row.svc_code,
                method: row.method,
                template: row.path_template,
                route_shape: row.route_shape,
                urn,
                enabled: true,
                state: row.state,
            });
        }

        Ok(RouteSnapshot {
            schema_version: AUTHZ_SNAPSHOT_SCHEMA_VERSION,
            version: format!("{}-{}", routes.len(), now),
            generated_ms: now,
            routes,
            user_perms,
        })
    }

    /// # 确保权限点存在
    ///
    /// URN 已存在就直接复用（存量 649 条也走这条路径）；不存在时按
    /// `(主体, 操作类型)` 找权限点，找到就只补一条 URN，找不到才建权限分组和
    /// 占位权限点。权限与 URN 是 1:N，同一服务的同一类操作共用一条权限。
    #[allow(clippy::result_large_err)]
    async fn ensure_perm(
        tx: &sea_orm::DatabaseTransaction,
        svc_code: &str,
        method: &str,
        template: &str,
        now: i64,
    ) -> Result<i64, SvcError> {
        let urn = format!("{method}:{template}");
        // 同一 URN 的并发上报串行化：后到的事务等前一个提交后再查，避免
        // 两边同时看不到记录、各建一套分组/权限，最后撞唯一约束失败。
        tx.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "select pg_advisory_xact_lock(hashtext($1)::bigint)",
            [urn.clone().into()],
        ))
        .await
        .map_err(DaoError::parse_db_err)?;
        if let Some(existing) = adm_perm_urn::Entity::find()
            .filter(adm_perm_urn::Column::Urn.eq(&urn))
            .one(tx)
            .await
            .map_err(DaoError::parse_db_err)?
        {
            let perm_id = existing.perm_id;
            // 路由在上一次对账里被标 stale 时，对应 URN 会被停用；服务重新
            // 上报同一路由时要恢复，否则快照里永远查不出来。
            if !existing.enabled {
                let mut active: adm_perm_urn::ActiveModel = existing.into();
                active.enabled = Set(true);
                active.update_ms = Set(now);
                active.update(tx).await.map_err(DaoError::parse_db_err)?;
            }
            return Ok(perm_id);
        }

        let (op_type_code, op_name) = op_type(method, template);
        let subject = sanitize_subject(svc_code);
        let perm_id = if let Some(existing) = adm_perm::Entity::find()
            .filter(adm_perm::Column::Subject.eq(&subject))
            .filter(adm_perm::Column::OpTypeCode.eq(op_type_code))
            .one(tx)
            .await
            .map_err(DaoError::parse_db_err)?
        {
            existing.id
        } else {
            let external =
                Self::ensure_group(tx, "001", "外部服务路由", "服务上报自动生成的外部服务接口权限", now)
                    .await?;
            // 三级分组名必须与 `adm_perm.subject` 完全一致（校验脚本据此断言），
            // 所以这里用规范化后的 subject，而不是原始 svc_code。
            let svc_group =
                Self::ensure_group(tx, &external.1, &subject, &format!("{svc_code} 服务路由"), now)
                    .await?;
            let op_group = Self::ensure_group(tx, &svc_group.1, op_name, op_name, now).await?;

            let id = Self::next_id()?;
            let active = adm_perm::ActiveModel {
                id: Set(id),
                group_id: Set(op_group.0),
                subject: Set(subject),
                op_type_code: Set(op_type_code.to_string()),
                name: Set(placeholder_name(svc_code, method, template)),
                sort_order: Set(10),
                remark: Set(Some("服务路由自动生成的占位权限点，确认后改名并启用".to_string())),
                enabled: Set(false),
                creater_id: Set(0),
                create_ms: Set(now),
                updater_id: Set(0),
                update_ms: Set(now),
            };
            active.insert(tx).await.map_err(DaoError::parse_db_err)?;
            id
        };

        adm_perm_urn::ActiveModel {
            id: Set(Self::next_id()?),
            perm_id: Set(perm_id),
            urn: Set(urn),
            enabled: Set(true),
            remark: Set(None),
            creater_id: Set(0),
            create_ms: Set(now),
            updater_id: Set(0),
            update_ms: Set(now),
        }
        .insert(tx)
        .await
        .map_err(DaoError::parse_db_err)?;
        Ok(perm_id)
    }

    /// # 找或建权限分组
    ///
    /// 返回 `(分组 ID, tree_code)`。`tree_code` 每次三级，父编码后追加三位序号；
    /// 与种子里的分组树同构，运行时新建不依赖预置迁移。
    #[allow(clippy::result_large_err)]
    async fn ensure_group(
        tx: &sea_orm::DatabaseTransaction,
        parent_code: &str,
        name: &str,
        remark: &str,
        now: i64,
    ) -> Result<(i64, String), SvcError> {
        let groups = adm_perm_group::Entity::find()
            .filter(adm_perm_group::Column::TreeCode.like(format!("{parent_code}%")))
            .all(tx)
            .await
            .map_err(DaoError::parse_db_err)?;
        let depth = parent_code.len() + 3;
        if let Some(group) = groups
            .iter()
            .find(|group| group.tree_code.len() == depth && group.name == name)
        {
            return Ok((group.id, group.tree_code.clone()));
        }
        let max_suffix = groups
            .iter()
            .filter(|group| group.tree_code.len() == depth)
            .filter_map(|group| group.tree_code[parent_code.len()..].parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        if max_suffix >= 999 {
            return Err(SvcError::NotFound(format!(
                "权限分组 {parent_code} 下的子分组已用尽"
            )));
        }
        let tree_code = format!("{parent_code}{:03}", max_suffix + 1);
        let id = Self::next_id()?;
        let active = adm_perm_group::ActiveModel {
            id: Set(id),
            tree_code: Set(tree_code.clone()),
            name: Set(name.to_string()),
            remark: Set(Some(remark.to_string())),
            enabled: Set(true),
            creater_id: Set(0),
            create_ms: Set(now),
            updater_id: Set(0),
            update_ms: Set(now),
        };
        active.insert(tx).await.map_err(DaoError::parse_db_err)?;
        Ok((id, tree_code))
    }

    fn next_id() -> Result<i64, SvcError> {
        idworker::next_id()
            .map(|id| id as i64)
            .map_err(|error| SvcError::Runtime(anyhow::anyhow!(error.to_string())))
    }
}

/// 校验方法与模板的基本形状
fn validate_route(method: &str, template: &str) -> Result<(), SvcError> {
    if method.is_empty()
        || method.len() > 10
        || !method.chars().all(|c| c.is_ascii_alphabetic())
    {
        return Err(SvcError::NotFound(format!("非法的 HTTP 方法: {method:?}")));
    }
    if !template.starts_with('/') || template.chars().count() > 200 {
        return Err(SvcError::NotFound(format!(
            "路由模板必须以 / 开头且不超过 200 字符: {template:?}"
        )));
    }
    if template.split('/').any(|segment| segment == "{}") {
        return Err(SvcError::NotFound(format!(
            "路由模板参数段不能为空: {template:?}"
        )));
    }
    Ok(())
}

/// # 路径形状
///
/// 参数段（`{id}` / `{jobId}`）统一成 `{}`，尾部通配段（`*` / `{*path}`）统一成 `*`。
/// 形状用于识别「同一位置只是参数名变了」的模板变更，不参与网关匹配。
pub fn route_shape(template: &str) -> String {
    template
        .split('/')
        .map(|segment| {
            if segment.starts_with('{') && segment.ends_with('}') {
                if segment.starts_with("{*") {
                    "*"
                } else {
                    "{}"
                }
            } else if segment == "*" {
                "*"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// 方法 + 路径后缀 → `(op_type_code, 中文名)`
fn op_type(method: &str, template: &str) -> (&'static str, &'static str) {
    match method {
        "DELETE" => ("del", "删除"),
        "PUT" => ("modify", "修改"),
        "POST" if template.ends_with("/sync") => ("sync", "同步"),
        "POST" => ("add", "新增"),
        _ => ("query", "查询"),
    }
}

/// 占位权限名：中文前缀 + 服务 + 方法 + 模板，截到 50 字符
fn placeholder_name(svc_code: &str, method: &str, template: &str) -> String {
    let name = format!("待命名 {svc_code} {method} {template}");
    name.chars().take(50).collect()
}

/// 外部服务的 `subject` 只允许稳定的编码形状：小写、连字符换下划线；与三级分组同名
fn sanitize_subject(svc_code: &str) -> String {
    let mut code: String = svc_code
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    code.truncate(50);
    if code.is_empty() {
        "route".to_string()
    } else {
        code
    }
}

fn truncate(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_normalizes_parameter_names_only() {
        assert_eq!(route_shape("/jobx/job/{id}"), "/jobx/job/{}");
        assert_eq!(route_shape("/jobx/job/{jobId}/detail"), "/jobx/job/{}/detail");
        assert_eq!(route_shape("/jobx/job/list"), "/jobx/job/list");
        assert_eq!(route_shape("/files/{*path}"), "/files/*");
        assert_eq!(route_shape("/files/*"), "/files/*");
    }

    #[test]
    fn op_type_maps_method_and_sync_suffix() {
        assert_eq!(op_type("GET", "/x/list").0, "query");
        assert_eq!(op_type("POST", "/x").0, "add");
        assert_eq!(op_type("POST", "/x/sync").0, "sync");
        assert_eq!(op_type("PUT", "/x").0, "modify");
        assert_eq!(op_type("DELETE", "/x/{id}").0, "del");
    }

    #[test]
    fn placeholder_is_chinese_and_bounded() {
        let name = placeholder_name(
            "jobx-svr",
            "GET",
            "/jobx/job/search/page-ex/very/long/path/that/keeps/going/and/going",
        );
        assert!(name.starts_with("待命名"));
        assert!(name.chars().count() <= 50);
    }

    #[test]
    fn rejects_obviously_bad_routes() {
        assert!(validate_route("GET", "/jobx/job").is_ok());
        assert!(validate_route("", "/jobx/job").is_err());
        assert!(validate_route("GET", "jobx/job").is_err());
        assert!(validate_route("GET", "/jobx/{}").is_err());
    }

    #[test]
    fn 快照契约是_urn_集合且不再下发_perm_id() {
        let snapshot = RouteSnapshot {
            schema_version: AUTHZ_SNAPSHOT_SCHEMA_VERSION,
            version: "1-0".to_string(),
            generated_ms: 0,
            routes: vec![RouteSnapshotItem {
                svc_code: "jobx-svr".to_string(),
                method: "GET".to_string(),
                template: "/jobx/job/{id}".to_string(),
                route_shape: "/jobx/job/{}".to_string(),
                urn: "GET:/jobx/job/{id}".to_string(),
                enabled: true,
                state: "active".to_string(),
            }],
            user_perms: std::collections::BTreeMap::from([(
                "u1".to_string(),
                vec!["GET:/jobx/job/{id}".to_string()],
            )]),
        };

        let value = serde_json::to_value(&snapshot).expect("快照应可序列化");
        assert_eq!(value["schemaVersion"], AUTHZ_SNAPSHOT_SCHEMA_VERSION);
        assert_eq!(value["userPerms"]["u1"][0], "GET:/jobx/job/{id}");
        assert!(
            value["routes"][0].get("permId").is_none(),
            "新快照不再下发 permId"
        );
        assert_eq!(value["routes"][0]["urn"], "GET:/jobx/job/{id}");
    }
}
