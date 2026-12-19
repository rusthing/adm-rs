//! # 路由注册对账与网关快照
//!
//! 权限数据（路由策略、分组归属、免授权白名单）只从各仓 `data/` 经
//! `perm-sync` 写入。本模块只读取库里已有事实：对账、白名单查询/启停、
//! 生成网关快照；启动阶段不导入、不写库。判定在网关执行。

use crate::mo::{
    adm_authn_whitelist, adm_perm, adm_perm_urn, adm_role, adm_role_perm, adm_role_user,
    adm_route_registry,
};
use robotech::dao::DaoError;
use robotech::db::get_db_conn;
use robotech::svc::SvcError;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use wheel_rs::time_utils::now_ms;

/// 网关鉴权模式，配置在网关侧；adm 只回给前端/运维看当前状态。
pub const MODE_OFF: &str = "off";
pub const MODE_AUDIT: &str = "audit";
pub const MODE_ENFORCE: &str = "enforce";

/// 网关快照 schema 版本。
///
/// `3` = 在 v2 基础上增加：
/// * 每条路由的 `accessPolicy`；
/// * `authnWhitelist`（免授权白名单，命中后仍要求认证）。
///
/// 契约见 gatex 仓库 `doc/authz-snapshot-contract.md`，改结构必须同步改文档。
/// 网关必须同时兼容 v2（缺这两块时按 `inherit` + 空白名单处理）。
pub const AUTHZ_SNAPSHOT_SCHEMA_VERSION: u32 = 3;

/// # 网关快照（唯一契约）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteSnapshot {
    pub schema_version: u32,
    pub version: u64,
    pub generated_at: i64,
    pub routes: Vec<RouteSnapshotItem>,
    pub user_perms: BTreeMap<String, Vec<String>>,
    pub authn_whitelist: Vec<AuthnWhitelistItem>,
    pub checksum: String,
}

/// 快照里的一条路由：URN + 启用状态 + 访问策略
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteSnapshotItem {
    pub urn: String,
    pub enabled: bool,
    /// `inherit` / `public` / `authn` / `authz` / `deny` / `api`
    pub access_policy: String,
}

/// 快照里的免授权白名单条目（只下发启用中的）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthnWhitelistItem {
    pub method: String,
    pub url: String,
    pub reason: String,
    /// auto / manual
    pub source: String,
}

/// 校验和输入：字段顺序固定，不含 `checksum` 本身
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotDigest<'a> {
    schema_version: u32,
    version: u64,
    generated_at: i64,
    routes: &'a [RouteSnapshotItem],
    user_perms: &'a BTreeMap<String, Vec<String>>,
    authn_whitelist: &'a [AuthnWhitelistItem],
}

impl RouteSnapshot {
    /// 按契约计算校验和：固定字段顺序 JSON 的 SHA-256 小写十六进制。
    pub fn compute_checksum(&self) -> Result<String, SvcError> {
        let digest = SnapshotDigest {
            schema_version: self.schema_version,
            version: self.version,
            generated_at: self.generated_at,
            routes: &self.routes,
            user_perms: &self.user_perms,
            authn_whitelist: &self.authn_whitelist,
        };
        let bytes = serde_json::to_vec(&digest).map_err(|error| {
            SvcError::Runtime(anyhow::anyhow!("计算权限快照校验和失败: {error}"))
        })?;
        Ok(hex(&Sha256::digest(&bytes)))
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// # 管理面查询入参
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteInspectQuery {
    #[serde(default)]
    pub urn: Option<String>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
}

/// # 管理面查询结果
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteInspectResult {
    pub query: String,
    /// `enabled` / `disabled` / `unreported`
    pub status: String,
    /// `ok` / `urn_disabled` / `urn_manually_disabled` / `urn_missing` /
    /// `perm_disabled` / `perm_missing` / `stale` / `unreported`
    pub reason: String,
    pub svc_code: Option<String>,
    pub template: Option<String>,
    pub route_state: Option<String>,
    pub access_policy: Option<String>,
    pub perm_id: Option<robotech::api::U64>,
    pub perm_name: Option<String>,
    pub perm_enabled: Option<bool>,
    pub urn_enabled: Option<bool>,
    pub urn_manual_disabled: Option<bool>,
}

/// # 路由登记行（只读投影）
///
/// 与 [`RouteSnapshotItem`] 的区别：快照是给网关判权用的、只留 URN 与策略；
/// 这里是给「接口目录」对账用的，带上服务、模板与落库状态，让调用方能自己
/// 算「代码里有、登记里没有」这类差集，不必再到 adm 里逐个 inspect。
///
/// 不放 `perm_id`：目录只关心「这条路由是否被权限体系接管」，那个信息由
/// `state` + `access_policy` 表达；`perm_id` 是 adm 内部主键，跨服务传递
/// 只会诱使别人 join 自己的库。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteRegistryRowVo {
    pub svc_code: String,
    pub method: String,
    /// 归一化形状，如 `/adm/user/{}`；`METHOD` + 它即 URN
    pub route_shape: String,
    /// 原始模板，如 `/adm/user/{id}`；展示与拼 URL 用这个
    pub path_template: String,
    /// `inherit` / `public` / `authn` / `authz` / `deny` / `api`
    pub access_policy: String,
    /// 落库状态，如 `ok` / `stale` / `unreported`
    pub state: String,
    pub first_seen_ms: i64,
    pub last_seen_ms: i64,
}

/// 登记表查询入参
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteRegistryRowsQuery {
    /// 只取某个服务的路由；缺省取全部
    #[serde(default)]
    pub svc_code: Option<String>,
}

/// 白名单查询入参
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthnWhitelistQuery {
    #[serde(default)]
    pub svc_code: Option<String>,
    /// 是否包含已停用条目（默认只返回启用中）
    #[serde(default)]
    pub include_disabled: bool,
    /// 只返回 `reviewed_ms` 早于该时间的条目（毫秒）；用于查长期未复核
    #[serde(default)]
    pub reviewed_before_ms: Option<i64>,
}

/// 白名单条目视图
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthnWhitelistView {
    pub svc_code: String,
    pub method: String,
    pub url: String,
    pub reason: String,
    pub source: String,
    pub enabled: bool,
    pub manual_disabled: bool,
    pub created_by: String,
    pub created_ms: i64,
    pub reviewed_ms: i64,
    pub updated_ms: i64,
}

/// 白名单启停入参
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthnWhitelistToggle {
    pub svc_code: String,
    pub method: String,
    pub url: String,
}

/// # 路由访问策略导入服务
pub struct AdmRouteRegistrySvc;

impl AdmRouteRegistrySvc {
    /// # 生成网关快照
    #[allow(clippy::result_large_err)]
    pub async fn build_snapshot(version: u64) -> Result<RouteSnapshot, SvcError> {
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

        let urn_rows = adm_perm_urn::Entity::find()
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let mut perm_urns: HashMap<i64, Vec<String>> = HashMap::new();
        let mut urn_enabled: HashMap<String, bool> = HashMap::new();
        for row in urn_rows {
            urn_enabled.insert(row.urn.clone(), row.enabled);
            if row.enabled {
                perm_urns.entry(row.perm_id).or_default().push(row.urn);
            }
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
            if row.state == "stale" {
                continue;
            }
            let urn = format!("{}:{}", row.method, row.path_template);
            let policy = row.access_policy.as_str();
            // 非 authz 路由没有权限点，也必须在快照里下发策略，否则网关只能
            // 回落到实例默认，`public`/`authn`/`deny` 就丢了。
            let enabled = if policy == "authz" {
                let perm_ok = row
                    .perm_id
                    .and_then(|perm_id| perm_map.get(&perm_id))
                    .is_some_and(|perm| perm.enabled);
                perm_ok && urn_enabled.get(&urn).copied().unwrap_or(false)
            } else {
                true
            };
            routes.push(RouteSnapshotItem {
                urn,
                enabled,
                access_policy: policy.to_string(),
            });
        }

        // 稳定排序：查询没有 ORDER BY，顺序不应影响快照内容与差异。
        routes.sort_by(|a, b| a.urn.cmp(&b.urn));
        let whitelist = adm_authn_whitelist::Entity::find()
            .filter(adm_authn_whitelist::Column::Enabled.eq(true))
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let mut authn_whitelist: Vec<AuthnWhitelistItem> = whitelist
            .into_iter()
            .map(|row| AuthnWhitelistItem {
                method: row.method,
                url: row.url,
                reason: row.reason,
                source: row.source,
            })
            .collect();
        authn_whitelist.sort_by(|a, b| {
            (a.method.as_str(), a.url.as_str()).cmp(&(b.method.as_str(), b.url.as_str()))
        });

        let mut snapshot = RouteSnapshot {
            schema_version: AUTHZ_SNAPSHOT_SCHEMA_VERSION,
            version,
            generated_at: now,
            routes,
            user_perms,
            authn_whitelist,
            checksum: String::new(),
        };
        snapshot.checksum = snapshot.compute_checksum()?;
        Ok(snapshot)
    }

    /// # 管理面查询：某条路径 / URN 的注册与启用情况
    #[allow(clippy::result_large_err)]
    pub async fn inspect(query: RouteInspectQuery) -> Result<RouteInspectResult, SvcError> {
        let (method, path) = parse_inspect_query(&query)?;
        let query_text = format!("{method}:{path}");
        let db = get_db_conn()?;

        let rows = adm_route_registry::Entity::find()
            .filter(adm_route_registry::Column::Method.eq(&method))
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let mut matched: Vec<adm_route_registry::Model> = rows
            .into_iter()
            .filter(|row| path_matches_template(&path, &row.path_template))
            .collect();
        matched.sort_by_key(|row| {
            (
                std::cmp::Reverse(row.path_template == path),
                std::cmp::Reverse(row.path_template.len()),
            )
        });

        let Some(row) = matched.into_iter().next() else {
            return Ok(RouteInspectResult {
                query: query_text,
                status: "unreported".to_string(),
                reason: "unreported".to_string(),
                svc_code: None,
                template: None,
                route_state: None,
                access_policy: None,
                perm_id: None,
                perm_name: None,
                perm_enabled: None,
                urn_enabled: None,
                urn_manual_disabled: None,
            });
        };

        let urn = format!("{}:{}", row.method, row.path_template);
        let urn_row = adm_perm_urn::Entity::find()
            .filter(adm_perm_urn::Column::Urn.eq(&urn))
            .one(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let perm = match row.perm_id {
            Some(perm_id) => adm_perm::Entity::find_by_id(perm_id)
                .one(db.as_ref())
                .await
                .map_err(DaoError::parse_db_err)?,
            None => None,
        };

        let (status, reason) = if row.state == "stale" {
            ("disabled", "stale")
        } else if row.access_policy != "authz" {
            ("enabled", "ok")
        } else if let Some(urn_row) = &urn_row {
            if urn_row.manual_disabled {
                ("disabled", "urn_manually_disabled")
            } else if !urn_row.enabled {
                ("disabled", "urn_disabled")
            } else if let Some(perm) = &perm {
                if perm.enabled {
                    ("enabled", "ok")
                } else {
                    ("disabled", "perm_disabled")
                }
            } else {
                ("disabled", "perm_missing")
            }
        } else {
            ("disabled", "urn_missing")
        };

        Ok(RouteInspectResult {
            query: query_text,
            status: status.to_string(),
            reason: reason.to_string(),
            svc_code: Some(row.svc_code.clone()),
            template: Some(row.path_template.clone()),
            route_state: Some(row.state.clone()),
            access_policy: Some(row.access_policy.clone()),
            perm_id: row.perm_id.map(robotech::api::U64::from),
            perm_name: perm.as_ref().map(|perm| perm.name.clone()),
            perm_enabled: perm.as_ref().map(|perm| perm.enabled),
            urn_enabled: urn_row.as_ref().map(|urn_row| urn_row.enabled),
            urn_manual_disabled: urn_row.as_ref().map(|urn_row| urn_row.manual_disabled),
        })
    }

    /// # 导出登记表（只读）
    ///
    /// 供「接口目录」跨服务对账：调用方拿这份行集与各服务 `/_meta/contract`
    /// 里的 `operationId` 求差集，就能分出「代码有、登记无」（权限欠账）与
    /// 「登记有、代码无」（stale）。
    ///
    /// 这里**不做**任何派生判断：启用与否、策略继承都在网关与 `inspect` 里算，
    /// 同一件事只算一次，否则目录里会出现第三套「有效策略」定义。
    #[allow(clippy::result_large_err)]
    pub async fn rows(query: RouteRegistryRowsQuery) -> Result<Vec<RouteRegistryRowVo>, SvcError> {
        let db = get_db_conn()?;
        let mut find = adm_route_registry::Entity::find();
        if let Some(svc_code) = query
            .svc_code
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            find = find.filter(adm_route_registry::Column::SvcCode.eq(svc_code));
        }
        let rows = find
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let mut views: Vec<RouteRegistryRowVo> = rows
            .into_iter()
            .map(|row| RouteRegistryRowVo {
                svc_code: row.svc_code,
                method: row.method,
                route_shape: row.route_shape,
                path_template: row.path_template,
                access_policy: row.access_policy,
                state: row.state,
                first_seen_ms: row.first_seen_ms,
                last_seen_ms: row.last_seen_ms,
            })
            .collect();
        views.sort_by(|a, b| {
            (&a.svc_code, &a.route_shape, &a.method).cmp(&(&b.svc_code, &b.route_shape, &b.method))
        });
        Ok(views)
    }

    /// # 查询免授权白名单
    #[allow(clippy::result_large_err)]
    pub async fn list_authn_whitelist(
        query: AuthnWhitelistQuery,
    ) -> Result<Vec<AuthnWhitelistView>, SvcError> {
        let db = get_db_conn()?;
        let mut find = adm_authn_whitelist::Entity::find();
        if let Some(svc_code) = query
            .svc_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            find = find.filter(adm_authn_whitelist::Column::SvcCode.eq(svc_code));
        }
        if !query.include_disabled {
            find = find.filter(adm_authn_whitelist::Column::Enabled.eq(true));
        }
        if let Some(before) = query.reviewed_before_ms {
            find = find.filter(adm_authn_whitelist::Column::ReviewedMs.lt(before));
        }
        let rows = find
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        Ok(rows
            .into_iter()
            .map(|row| AuthnWhitelistView {
                svc_code: row.svc_code,
                method: row.method,
                url: row.url,
                reason: row.reason,
                source: row.source,
                enabled: row.enabled,
                manual_disabled: row.manual_disabled,
                created_by: row.created_by,
                created_ms: row.created_ms,
                reviewed_ms: row.reviewed_ms,
                updated_ms: row.updated_ms,
            })
            .collect())
    }

    /// # 启用/停用白名单条目
    ///
    /// 人工停用会写 `manual_disabled = true`，之后导入不会自动复活。
    #[allow(clippy::result_large_err)]
    pub async fn set_authn_whitelist_enabled(
        toggle: AuthnWhitelistToggle,
        enabled: bool,
    ) -> Result<AuthnWhitelistView, SvcError> {
        let db = get_db_conn()?;
        let now = now_ms() as i64;
        let method = toggle.method.trim().to_ascii_uppercase();
        let url = toggle.url.trim().to_string();
        let row = adm_authn_whitelist::Entity::find()
            .filter(adm_authn_whitelist::Column::SvcCode.eq(toggle.svc_code.trim()))
            .filter(adm_authn_whitelist::Column::Method.eq(&method))
            .filter(adm_authn_whitelist::Column::Url.eq(&url))
            .one(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?
            .ok_or_else(|| {
                SvcError::NotFound(format!(
                    "白名单条目不存在：{} {method} {url}",
                    toggle.svc_code
                ))
            })?;
        let mut active: adm_authn_whitelist::ActiveModel = row.into();
        active.enabled = Set(enabled);
        active.manual_disabled = Set(!enabled);
        active.updated_ms = Set(now);
        if enabled {
            active.reviewed_ms = Set(now);
        }
        let updated = active
            .update(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        crate::utils::publish_authz_snapshot("白名单启停");
        Ok(AuthnWhitelistView {
            svc_code: updated.svc_code,
            method: updated.method,
            url: updated.url,
            reason: updated.reason,
            source: updated.source,
            enabled: updated.enabled,
            manual_disabled: updated.manual_disabled,
            created_by: updated.created_by,
            created_ms: updated.created_ms,
            reviewed_ms: updated.reviewed_ms,
            updated_ms: updated.updated_ms,
        })
    }
}

fn validate_route(method: &str, template: &str) -> Result<(), SvcError> {
    if method.is_empty() || method.len() > 10 || !method.chars().all(|c| c.is_ascii_alphabetic()) {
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
pub fn route_shape(template: &str) -> String {
    template
        .split('/')
        .map(|segment| {
            if segment.starts_with('{') && segment.ends_with('}') {
                if segment.starts_with("{*") { "*" } else { "{}" }
            } else if segment == "*" {
                "*"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// 解析分组路径（`/` 分隔）。
fn parse_inspect_query(query: &RouteInspectQuery) -> Result<(String, String), SvcError> {
    if let Some(urn) = query
        .urn
        .as_deref()
        .map(str::trim)
        .filter(|urn| !urn.is_empty())
    {
        let Some((method, path)) = urn.split_once(':') else {
            return Err(SvcError::NotFound(format!(
                "URN 必须形如 METHOD:/path: {urn:?}"
            )));
        };
        let method = method.trim().to_ascii_uppercase();
        let path = path.trim().to_string();
        validate_route(&method, &path)?;
        return Ok((method, path));
    }
    let method = query
        .method
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase();
    let path = query.path.as_deref().unwrap_or_default().trim().to_string();
    if path.is_empty() {
        return Err(SvcError::NotFound(
            "必须提供 urn，或同时提供 method 和 path".to_string(),
        ));
    }
    validate_route(&method, &path)?;
    Ok((method, path))
}

fn path_matches_template(path: &str, template: &str) -> bool {
    if path == template {
        return true;
    }
    let path_segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let template_segments: Vec<&str> = template.trim_start_matches('/').split('/').collect();
    let mut index = 0usize;
    while index < template_segments.len() {
        let segment = template_segments[index];
        if segment == "*" || segment.starts_with("{*") {
            return true;
        }
        if index >= path_segments.len() {
            return false;
        }
        let is_param = segment.starts_with('{') && segment.ends_with('}');
        if !is_param && segment != path_segments[index] {
            return false;
        }
        index += 1;
    }
    index == path_segments.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_normalizes_parameter_names_only() {
        assert_eq!(route_shape("/jobx/job/{id}"), "/jobx/job/{}");
        assert_eq!(
            route_shape("/jobx/job/{jobId}/detail"),
            "/jobx/job/{}/detail"
        );
        assert_eq!(route_shape("/jobx/job/list"), "/jobx/job/list");
        assert_eq!(route_shape("/files/{*path}"), "/files/*");
    }

    fn 快照契约是_schema_3_携带策略与白名单() {
        let mut snapshot = RouteSnapshot {
            schema_version: AUTHZ_SNAPSHOT_SCHEMA_VERSION,
            version: 42,
            generated_at: 0,
            routes: vec![RouteSnapshotItem {
                urn: "GET:/jobx/job/{id}".to_string(),
                enabled: true,
                access_policy: "authz".to_string(),
            }],
            user_perms: std::collections::BTreeMap::from([(
                "u1".to_string(),
                vec!["GET:/jobx/job/{id}".to_string()],
            )]),
            authn_whitelist: vec![AuthnWhitelistItem {
                method: "GET".to_string(),
                url: "/jobx/overview/summary".to_string(),
                reason: "首页统计".to_string(),
                source: "auto".to_string(),
            }],
            checksum: String::new(),
        };
        snapshot.checksum = snapshot.compute_checksum().expect("校验和应可计算");

        let value = serde_json::to_value(&snapshot).expect("快照应可序列化");
        assert_eq!(value["schemaVersion"], 3);
        assert_eq!(value["routes"][0]["accessPolicy"], "authz");
        assert_eq!(value["authnWhitelist"][0]["url"], "/jobx/overview/summary");
        assert_eq!(value["authnWhitelist"][0]["source"], "auto");
        assert_eq!(value["checksum"].as_str().map(str::len), Some(64));

        let mut tampered = snapshot.clone();
        tampered.authn_whitelist[0].reason = "被篡改".to_string();
        assert_ne!(tampered.compute_checksum().unwrap(), snapshot.checksum);
    }

    #[test]
    fn 真实路径可匹配路由模板() {
        assert!(path_matches_template("/jobx/job/123", "/jobx/job/{id}"));
        assert!(path_matches_template("/jobx/job/list", "/jobx/job/{id}"));
        assert!(!path_matches_template(
            "/jobx/job/123/detail",
            "/jobx/job/{id}"
        ));
    }
}
