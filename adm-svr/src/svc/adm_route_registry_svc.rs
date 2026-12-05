//! # 服务路由访问策略导入与网关快照
//!
//! 访问策略、分组归属与免授权白名单的唯一来源是每个服务仓库的声明文件
//! `config/route-policies/*.yaml`。服务不再启动自报，adm 也不再提供上报 HTTP
//! 接口；导入与校验是唯一保留的自动化链路。
//!
//! ## 导入规则
//!
//! * 声明文件覆盖到的路由 → upsert `adm_route_registry`，状态 `active`；
//! * 本次文件里消失的路由 → 标 `stale`，对应 URN 自动停用（人工停用的不动）；
//! * `authz` 路由 → 按声明文件的分组解析到代码定义的分组目录，复用/新建完整
//!   权限点（`enabled = true`），不建占位权限；
//! * `authn` / `public` / `deny` / `api` 路由 → 不建权限点，只登记策略；
//! * 免授权白名单 → upsert，`manual_disabled = true` 的条目导入不得重新启用；
//! * 白名单与 `deny` / `api` 策略冲突 → 整份导入拒绝；与 `authz` / `public`
//!   冲突 → 告警但允许，白名单优先且命中后仍要求认证。
//!
//! 判定在网关执行，本模块只负责事实与快照。

use crate::mo::{
    adm_authn_whitelist, adm_perm, adm_perm_urn, adm_role, adm_role_perm, adm_role_user,
    adm_route_registry,
};
use crate::svc::perm_group_catalog::{ensure_leaf_group_in_tx, resolve_leaf};
use robotech::dao::{begin_transaction, commit_transaction, DaoError};
use robotech::db::get_db_conn;
use robotech::svc::SvcError;
use robotech::web::route_policy::{
    AccessPolicy, AuthnWhitelistRule, PolicyValidation, RoutePolicyEntry, RoutePolicyFile,
    WhitelistSource, effective_policy, parse_and_validate,
};
use robotech::web::RouteSpec;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseBackend, EntityTrait, QueryFilter, Set,
    Statement,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use tracing::warn;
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

/// 服务上报允许的操作类型；与 `ck_adm_perm_op_type` 闭集保持一致。
pub const ROUTE_OP_TYPES: [&str; 10] = [
    "query",
    "add",
    "modify",
    "del",
    "reorder",
    "sync",
    "reset_password",
    "unlock",
    "import",
    "export",
];

/// 权限点备注。
const ROUTE_PERM_REMARK: &str = "路由访问策略声明自动生成";

/// 分组路径最多 9 段：`tree_code` 每级 3 位、总长 30，根占 3 位。
const PERM_GROUP_MAX_SEGMENTS: usize = 9;

/// # 导入结果
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutePolicyImportResult {
    pub service: String,
    /// 声明文件里的路由数
    pub routes: usize,
    /// 新建的登记行
    pub created: usize,
    /// 更新/确认的登记行
    pub updated: usize,
    /// 本次消失、标为 stale 的登记行
    pub stale: usize,
    /// 新启用/更新的白名单条目
    pub whitelist_upserted: usize,
    /// 文件里消失后被自动停用的自动白名单条目
    pub whitelist_disabled: usize,
    /// 冲突告警（不阻断导入）
    pub conflicts: Vec<String>,
}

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
    /// # 导入一份声明文件（进程内入口）
    ///
    /// `specs` 是本仓库真实注册的路由表；外部服务文件在 adm 侧没有代码清单，
    /// 传空切片即可，代码差异由服务自己的 CI/启动校验负责。
    #[allow(clippy::result_large_err)]
    pub async fn import_yaml(
        yaml: &str,
        specs: &[RouteSpec],
    ) -> Result<RoutePolicyImportResult, SvcError> {
        let (file, validation) = parse_and_validate(yaml, specs)
            .map_err(|error| SvcError::NotFound(error))?;
        // 防止「文件名不叫 adm-svr.yaml」绕过代码清单比对：adm 自身声明必须带
        // 真实路由清单，否则可以把任意路由声明成 public。
        if specs.is_empty() && file.service.trim() == "adm-svr" {
            return Err(SvcError::NotFound(
                "adm-svr 声明必须与代码路由清单一起校验；请通过目录导入或传入 specs"
                    .to_string(),
            ));
        }
        Self::ensure_importable(&file, &validation)?;

        let db = get_db_conn()?;
        let tx = begin_transaction(db.as_ref()).await?;
        let result = Self::import_in_tx(&tx, &file, &validation).await?;
        commit_transaction(tx).await?;
        crate::utils::publish_authz_snapshot("路由访问策略导入");
        Ok(result)
    }

    /// 导入器对外暴露的校验入口（供 CI / 管理面预览）
    pub fn validate_yaml(
        yaml: &str,
        specs: &[RouteSpec],
    ) -> Result<(RoutePolicyFile, PolicyValidation), SvcError> {
        parse_and_validate(yaml, specs).map_err(SvcError::NotFound)
    }

    fn ensure_importable(
        _file: &RoutePolicyFile,
        validation: &PolicyValidation,
    ) -> Result<(), SvcError> {
        if !validation.errors.is_empty() {
            return Err(SvcError::NotFound(format!(
                "声明文件校验失败，整份导入拒绝：{}",
                validation.errors.join("；")
            )));
        }
        if !validation.file_only.is_empty() {
            let items: Vec<String> = validation
                .file_only
                .iter()
                .map(|key| format!("{} {}", key.method, key.path))
                .collect();
            return Err(SvcError::NotFound(format!(
                "声明文件中的路由在代码里不存在，整份导入拒绝：{}",
                items.join("；")
            )));
        }
        Ok(())
    }

    /// # 导入（事务内）
    #[allow(clippy::result_large_err)]
    #[doc(hidden)]
    pub async fn import_in_tx(
        tx: &sea_orm::DatabaseTransaction,
        file: &RoutePolicyFile,
        validation: &PolicyValidation,
    ) -> Result<RoutePolicyImportResult, SvcError> {
        let svc_code = file.service.trim();
        if svc_code.is_empty() || svc_code.chars().count() > 50 {
            return Err(SvcError::NotFound("service 不能为空且不超过 50 字符".to_string()));
        }
        let now = now_ms() as i64;

        for conflict in &validation.conflicts {
            warn!(service = %svc_code, %conflict, "白名单与路由策略冲突");
        }

        let existing = adm_route_registry::Entity::find()
            .filter(adm_route_registry::Column::SvcCode.eq(svc_code))
            .all(tx)
            .await
            .map_err(DaoError::parse_db_err)?;
        let mut by_shape: HashMap<(String, String), adm_route_registry::Model> = existing
            .into_iter()
            .map(|row| ((row.method.clone(), row.route_shape.clone()), row))
            .collect();

        let mut created = 0usize;
        let mut updated = 0usize;
        for route in &file.routes {
            let policy = effective_policy(file, route);
            let normalized = normalize_declared_route(route, policy)?;
            let shape = route_shape(&normalized.template);
            let perm_id = Self::sync_perm(tx, &normalized, policy, now).await?;
            match by_shape.remove(&(normalized.method.clone(), shape.clone())) {
                Some(row) => {
                    let mut active: adm_route_registry::ActiveModel = row.into();
                    active.path_template = Set(normalized.template.clone());
                    active.perm_id = Set(perm_id);
                    active.state = Set("active".to_string());
                    active.access_policy = Set(policy_str(policy).to_string());
                    active.version_hash = Set(String::new());
                    active.last_seen_ms = Set(now);
                    active.updater_id = Set(0);
                    active.update_ms = Set(now);
                    active.update(tx).await.map_err(DaoError::parse_db_err)?;
                    updated += 1;
                }
                None => {
                    adm_route_registry::ActiveModel {
                        id: Set(Self::next_id()?),
                        svc_code: Set(svc_code.to_string()),
                        method: Set(normalized.method.clone()),
                        route_shape: Set(shape),
                        path_template: Set(normalized.template.clone()),
                        perm_id: Set(perm_id),
                        state: Set("active".to_string()),
                        access_policy: Set(policy_str(policy).to_string()),
                        version_hash: Set(String::new()),
                        first_seen_ms: Set(now),
                        last_seen_ms: Set(now),
                        creater_id: Set(0),
                        create_ms: Set(now),
                        updater_id: Set(0),
                        update_ms: Set(now),
                    }
                    .insert(tx)
                    .await
                    .map_err(DaoError::parse_db_err)?;
                    created += 1;
                }
            }
        }

        // 本次文件里消失的路由：标 stale，并停用对应 URN（人工停用的不动）。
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
            active.update(tx).await.map_err(DaoError::parse_db_err)?;
            disable_urn_if_not_manual(tx, &urn, now).await?;
            stale += 1;
        }

        let (whitelist_upserted, whitelist_disabled) =
            Self::merge_whitelist(tx, svc_code, &file.authn_whitelist, now).await?;

        Ok(RoutePolicyImportResult {
            service: svc_code.to_string(),
            routes: file.routes.len(),
            created,
            updated,
            stale,
            whitelist_upserted,
            whitelist_disabled,
            conflicts: validation.conflicts.clone(),
        })
    }

    /// # adm 自身声明文件启动导入
    ///
    /// 从配置目录读取全部 `*.yaml`。失败只记错误日志，不影响启动；
    /// 网关快照仍会按库里已有事实生成。
    pub fn setup_startup_import(dir: Option<String>) {
        // 无论是否配置目录，都先校验仓库内自带的 adm 声明文件，保证启动阶段
        // 就能发现「代码有但未声明」；目录导入负责落库与外部服务文件。
        Self::check_embedded_adm_declaration();
        let Some(dir) = dir.filter(|dir| !dir.trim().is_empty()) else {
            return;
        };
        tokio::spawn(async move {
            let specs = robotech::web::collect_route_specs();
            let entries = match std::fs::read_dir(dir.trim()) {
                Ok(entries) => entries,
                Err(error) => {
                    tracing::error!(dir = %dir, %error, "读取路由声明目录失败");
                    return;
                }
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("yaml") {
                    continue;
                }
                let Ok(yaml) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let specs = if path.file_name().and_then(|name| name.to_str())
                    == Some("adm-svr.yaml")
                {
                    specs.as_slice()
                } else {
                    &[]
                };
                match Self::import_yaml(&yaml, specs).await {
                    Ok(result) => tracing::info!(
                        file = %path.display(),
                        service = %result.service,
                        routes = result.routes,
                        created = result.created,
                        updated = result.updated,
                        stale = result.stale,
                        whitelist = result.whitelist_upserted,
                        "路由访问策略导入完成"
                    ),
                    Err(error) => {
                        tracing::error!(file = %path.display(), %error, "路由访问策略导入失败")
                    }
                }
            }
        });
    }

    /// 校验仓库内自带的 adm 声明文件；只记日志，不阻塞启动。
    fn check_embedded_adm_declaration() {
        let yaml = include_str!("../../config/route-policies/adm-svr.yaml");
        let specs = robotech::web::collect_route_specs();
        match robotech::web::route_policy::parse_and_validate(yaml, &specs) {
            Ok((_, validation)) => {
                for error in &validation.errors {
                    tracing::error!(%error, "adm 声明文件校验失败");
                }
                for route in &validation.code_only {
                    tracing::error!(
                        method = %route.method,
                        path = %route.path,
                        "代码里有但声明文件没写，按未登记处理"
                    );
                }
                for route in &validation.file_only {
                    tracing::error!(
                        method = %route.method,
                        path = %route.path,
                        "声明文件写了但代码里没有注册"
                    );
                }
                if validation.errors.is_empty()
                    && validation.code_only.is_empty()
                    && validation.file_only.is_empty()
                {
                    tracing::info!(routes = specs.len(), "adm 声明文件校验通过");
                }
            }
            Err(error) => tracing::error!(%error, "adm 声明文件解析失败"),
        }
    }

    /// # 从目录导入全部声明文件
    ///
    /// 目录内每个 `*.yaml` 视为一个服务。`adm-svr.yaml` 会同时与 adm 自身真实
    /// 注册的路由表比对；外部服务文件在 adm 侧没有代码清单，代码差异由服务
    /// 自己的 CI/启动校验负责。
    #[allow(clippy::result_large_err)]
    pub async fn import_dir(dir: &str) -> Result<Vec<RoutePolicyImportResult>, SvcError> {
        let entries = std::fs::read_dir(dir)
            .map_err(|error| SvcError::NotFound(format!("读取声明目录 {dir} 失败: {error}")))?;
        let mut paths: Vec<std::path::PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("yaml"))
            .collect();
        paths.sort();
        let specs = robotech::web::collect_route_specs();
        let mut results = Vec::with_capacity(paths.len());
        for path in paths {
            let yaml = std::fs::read_to_string(&path).map_err(|error| {
                SvcError::NotFound(format!("读取声明文件 {} 失败: {error}", path.display()))
            })?;
            let use_specs = path.file_name().and_then(|name| name.to_str()) == Some("adm-svr.yaml");
            let result = Self::import_yaml(&yaml, if use_specs { specs.as_slice() } else { &[] })
                .await?;
            results.push(result);
        }
        Ok(results)
    }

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

    /// # 查询免授权白名单
    #[allow(clippy::result_large_err)]
    pub async fn list_authn_whitelist(
        query: AuthnWhitelistQuery,
    ) -> Result<Vec<AuthnWhitelistView>, SvcError> {
        let db = get_db_conn()?;
        let mut find = adm_authn_whitelist::Entity::find();
        if let Some(svc_code) = query.svc_code.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            find = find.filter(adm_authn_whitelist::Column::SvcCode.eq(svc_code));
        }
        if !query.include_disabled {
            find = find.filter(adm_authn_whitelist::Column::Enabled.eq(true));
        }
        if let Some(before) = query.reviewed_before_ms {
            find = find.filter(adm_authn_whitelist::Column::ReviewedMs.lt(before));
        }
        let rows = find.all(db.as_ref()).await.map_err(DaoError::parse_db_err)?;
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
        let updated = active.update(db.as_ref()).await.map_err(DaoError::parse_db_err)?;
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

    /// 按 URN 复用/新建权限点，并同步启用状态。
    #[allow(clippy::result_large_err)]
    async fn sync_perm(
        tx: &sea_orm::DatabaseTransaction,
        route: &DeclaredRoute,
        policy: AccessPolicy,
        now: i64,
    ) -> Result<Option<i64>, SvcError> {
        let urn = format!("{}:{}", route.method, route.template);
        tx.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "select pg_advisory_xact_lock(hashtext($1)::bigint)",
            [urn.clone().into()],
        ))
        .await
        .map_err(DaoError::parse_db_err)?;

        let existing_urn = adm_perm_urn::Entity::find()
            .filter(adm_perm_urn::Column::Urn.eq(&urn))
            .one(tx)
            .await
            .map_err(DaoError::parse_db_err)?;

        if policy != AccessPolicy::Authz {
            // 非 authz 路由不应保留可判定的权限点；已有 URN 自动停用，
            // 人工停用的保持原样。
            disable_urn_if_not_manual(tx, &urn, now).await?;
            return Ok(existing_urn.map(|row| row.perm_id));
        }

        let perm_id = match &existing_urn {
            Some(urn_row) => {
                let perm = adm_perm::Entity::find_by_id(urn_row.perm_id)
                    .one(tx)
                    .await
                    .map_err(DaoError::parse_db_err)?
                    .ok_or_else(|| {
                        SvcError::NotFound(format!(
                            "URN {urn} 指向的权限点 {} 不存在，需人工修复",
                            urn_row.perm_id
                        ))
                    })?;
                if is_placeholder_perm(&perm) {
                    Self::find_or_create_perm(tx, route, now).await?
                } else {
                    perm.id
                }
            }
            None => Self::find_or_create_perm(tx, route, now).await?,
        };

        match existing_urn {
            Some(mut urn_row) => {
                let mut changed = false;
                if urn_row.perm_id != perm_id {
                    urn_row.perm_id = perm_id;
                    changed = true;
                }
                if should_restore_urn(urn_row.enabled, urn_row.manual_disabled) {
                    urn_row.enabled = true;
                    urn_row.manual_disabled = false;
                    changed = true;
                }
                if changed {
                    let mut active: adm_perm_urn::ActiveModel = urn_row.into();
                    active.update_ms = Set(now);
                    active.update(tx).await.map_err(DaoError::parse_db_err)?;
                }
            }
            None => {
                adm_perm_urn::ActiveModel {
                    id: Set(Self::next_id()?),
                    perm_id: Set(perm_id),
                    urn: Set(urn),
                    enabled: Set(true),
                    manual_disabled: Set(false),
                    remark: Set(None),
                    creater_id: Set(0),
                    create_ms: Set(now),
                    updater_id: Set(0),
                    update_ms: Set(now),
                }
                .insert(tx)
                .await
                .map_err(DaoError::parse_db_err)?;
            }
        }
        Ok(Some(perm_id))
    }

    #[allow(clippy::result_large_err)]
    async fn find_or_create_perm(
        tx: &sea_orm::DatabaseTransaction,
        route: &DeclaredRoute,
        now: i64,
    ) -> Result<i64, SvcError> {
        let group = route.group.as_ref().ok_or_else(|| {
            SvcError::NotFound(format!(
                "{} {} 声明为 authz 但没有 group；新建权限点必须给出分组",
                route.method, route.template
            ))
        })?;
        let leaf_group_id = Self::ensure_group_path(tx, group, &route.op_type, now).await?;
        let subject = group.last().cloned().unwrap_or_default();
        if let Some(existing) = Self::find_perm(tx, &subject, &route.op_type, leaf_group_id).await?
        {
            return Ok(existing.id);
        }
        let id = Self::next_id()?;
        adm_perm::ActiveModel {
            id: Set(id),
            group_id: Set(leaf_group_id),
            subject: Set(subject.clone()),
            op_type_code: Set(route.op_type.clone()),
            name: Set(truncate(&format!("{subject}-{}", route.op_type), 50)),
            sort_order: Set(10),
            remark: Set(Some(ROUTE_PERM_REMARK.to_string())),
            enabled: Set(true),
            creater_id: Set(0),
            create_ms: Set(now),
            updater_id: Set(0),
            update_ms: Set(now),
        }
        .insert(tx)
        .await
        .map_err(DaoError::parse_db_err)?;
        Ok(id)
    }

    #[allow(clippy::result_large_err)]
    async fn find_perm(
        tx: &sea_orm::DatabaseTransaction,
        subject: &str,
        op_type: &str,
        group_id: i64,
    ) -> Result<Option<adm_perm::Model>, SvcError> {
        Ok(adm_perm::Entity::find()
            .filter(adm_perm::Column::GroupId.eq(group_id))
            .filter(adm_perm::Column::Subject.eq(subject))
            .filter(adm_perm::Column::OpTypeCode.eq(op_type))
            .one(tx)
            .await
            .map_err(DaoError::parse_db_err)?)
    }

    #[allow(clippy::result_large_err)]
    async fn ensure_group_path(
        tx: &sea_orm::DatabaseTransaction,
        path: &[String],
        op_type: &str,
        now: i64,
    ) -> Result<i64, SvcError> {
        let leaf = resolve_leaf(path, op_type).ok_or_else(|| {
            SvcError::NotFound(format!(
                "分组路径 {} 不在代码定义的权限分组目录中（操作类型 {op_type}）；整份导入已拒绝",
                path.join("/")
            ))
        })?;
        ensure_leaf_group_in_tx(tx, leaf, now).await
    }

    /// 合并白名单：新条目插入，老条目更新；人工停用的不得复活。
    #[allow(clippy::result_large_err)]
    async fn merge_whitelist(
        tx: &sea_orm::DatabaseTransaction,
        svc_code: &str,
        rules: &[AuthnWhitelistRule],
        now: i64,
    ) -> Result<(usize, usize), SvcError> {
        let existing = adm_authn_whitelist::Entity::find()
            .filter(adm_authn_whitelist::Column::SvcCode.eq(svc_code))
            .all(tx)
            .await
            .map_err(DaoError::parse_db_err)?;
        let mut by_key: HashMap<(String, String), adm_authn_whitelist::Model> = existing
            .into_iter()
            .map(|row| ((row.method.clone(), row.url.clone()), row))
            .collect();

        let mut upserted = 0usize;
        for rule in rules {
            let method = rule.method.trim().to_ascii_uppercase();
            let url = rule.path.trim().to_string();
            let source = rule.source.as_str().to_string();
            match by_key.remove(&(method.clone(), url.clone())) {
                Some(row) => {
                    // 人工停用优先：任何导入都不能把它重新打开。
                    if row.manual_disabled {
                        continue;
                    }
                    let existing_source = row.source.clone();
                    let mut active: adm_authn_whitelist::ActiveModel = row.into();
                    // 人工维护的条目不被自动推导覆盖。
                    if existing_source != "manual" || rule.source == WhitelistSource::Manual {
                        active.reason = Set(rule.reason.trim().to_string());
                        active.source = Set(source);
                    }
                    active.enabled = Set(rule.enabled);
                    // 复核时间只由人工启停/复核刷新；自动导入不刷新，
                    // 否则 `reviewed_before_ms` 永远查不出长期未复核条目。
                    active.updated_ms = Set(now);
                    active.update(tx).await.map_err(DaoError::parse_db_err)?;
                    upserted += 1;
                }
                None => {
                    adm_authn_whitelist::ActiveModel {
                        id: Set(Self::next_id()?),
                        svc_code: Set(svc_code.to_string()),
                        method: Set(method),
                        url: Set(url),
                        reason: Set(rule.reason.trim().to_string()),
                        source: Set(source),
                        enabled: Set(rule.enabled),
                        manual_disabled: Set(false),
                        created_by: Set("import".to_string()),
                        created_ms: Set(now),
                        reviewed_ms: Set(now),
                        updated_ms: Set(now),
                    }
                    .insert(tx)
                    .await
                    .map_err(DaoError::parse_db_err)?;
                    upserted += 1;
                }
            }
        }

        // 文件里消失的自动条目：停用但保留审计；人工条目不自动处理。
        let mut disabled = 0usize;
        for (_, row) in by_key {
            if row.source != "auto" || row.manual_disabled || !row.enabled {
                continue;
            }
            let mut active: adm_authn_whitelist::ActiveModel = row.into();
            active.enabled = Set(false);
            active.updated_ms = Set(now);
            active.update(tx).await.map_err(DaoError::parse_db_err)?;
            disabled += 1;
        }
        Ok((upserted, disabled))
    }

    fn next_id() -> Result<i64, SvcError> {
        idworker::next_id()
            .map(|id| id as i64)
            .map_err(|error| SvcError::Runtime(anyhow::anyhow!(error.to_string())))
    }
}

/// 归一化后的声明路由
#[derive(Debug, Clone)]
struct DeclaredRoute {
    method: String,
    template: String,
    group: Option<Vec<String>>,
    op_type: String,
}

/// 校验并归一化一条声明路由。
fn normalize_declared_route(
    route: &RoutePolicyEntry,
    policy: AccessPolicy,
) -> Result<DeclaredRoute, SvcError> {
    let method = route.method.trim().to_ascii_uppercase();
    let template = route.path.trim().to_string();
    validate_route(&method, &template)?;
    let op_type = op_type_for(&method, &route.path).to_string();
    let group = match route.group.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
        Some(raw) => Some(parse_group_path(raw)?),
        None => None,
    };
    if policy == AccessPolicy::Authz && group.is_none() {
        return Err(SvcError::NotFound(format!(
            "{method}:{template} 声明为 authz 但没有 group；新建权限点必须给出分组"
        )));
    }
    Ok(DeclaredRoute {
        method,
        template,
        group,
        op_type,
    })
}

/// 从 HTTP 方法 + 路径推导操作类型 code。
pub(crate) fn op_type_for(method: &str, path: &str) -> &'static str {
    match method {
        "DELETE" => "del",
        "PUT" => "modify",
        "POST" if path.ends_with("/sync") => "sync",
        // 排序是对既有记录的修改，归到「修改」操作类型；历史种子没有「排序」叶子。
        "POST" if path.ends_with("/reorder") => "modify",
        "POST" if path.ends_with("/reset-password") => "reset_password",
        "POST" if path.ends_with("/unlock") => "unlock",
        "POST" => "add",
        _ => "query",
    }
}

fn policy_str(policy: AccessPolicy) -> &'static str {
    match policy {
        AccessPolicy::Inherit => "inherit",
        AccessPolicy::Public => "public",
        AccessPolicy::Authn => "authn",
        AccessPolicy::Authz => "authz",
        AccessPolicy::Deny => "deny",
        AccessPolicy::Api => "api",
    }
}

async fn disable_urn_if_not_manual(
    tx: &sea_orm::DatabaseTransaction,
    urn: &str,
    now: i64,
) -> Result<(), SvcError> {
    let Some(urn_row) = adm_perm_urn::Entity::find()
        .filter(adm_perm_urn::Column::Urn.eq(urn))
        .one(tx)
        .await
        .map_err(DaoError::parse_db_err)?
    else {
        return Ok(());
    };
    if !urn_row.enabled || urn_row.manual_disabled {
        return Ok(());
    }
    let mut active: adm_perm_urn::ActiveModel = urn_row.into();
    active.enabled = Set(false);
    active.update_ms = Set(now);
    active.update(tx).await.map_err(DaoError::parse_db_err)?;
    Ok(())
}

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

/// 解析分组路径（`/` 分隔）。
fn parse_group_path(raw: &str) -> Result<Vec<String>, SvcError> {
    let normalized = raw.trim().replace("::", "/");
    if normalized.is_empty() {
        return Err(SvcError::NotFound(
            "分组路径缺失；声明必须携带分组全路径，整份导入已拒绝".to_string(),
        ));
    }
    if normalized.starts_with('/') || normalized.ends_with('/') {
        return Err(SvcError::NotFound(format!(
            "分组路径不能以分隔符开头或结尾: {raw:?}；整份导入已拒绝"
        )));
    }
    let segments: Vec<String> = normalized.split('/').map(str::to_string).collect();
    if segments
        .iter()
        .any(|segment| segment.is_empty() || segment.trim() != segment)
    {
        return Err(SvcError::NotFound(format!(
            "分组路径存在空段或首尾空白: {raw:?}；整份导入已拒绝"
        )));
    }
    if segments.len() > PERM_GROUP_MAX_SEGMENTS {
        return Err(SvcError::NotFound(format!(
            "分组路径最多 {PERM_GROUP_MAX_SEGMENTS} 级: {raw:?}；整份导入已拒绝"
        )));
    }
    // 段内允许普通空格：内置分组目录本就有 `widget 数据`，校验必须与目录一致；
    // 空段、段首尾空白、控制字符仍然拒绝。
    if let Some(segment) = segments
        .iter()
        .find(|segment| segment.chars().count() > 50 || segment.chars().any(char::is_control))
    {
        return Err(SvcError::NotFound(format!(
            "分组路径的每一级必须为 1..=50 字符且不含控制字符: {segment:?}；整份导入已拒绝"
        )));
    }
    Ok(segments)
}

fn is_placeholder_perm(perm: &adm_perm::Model) -> bool {
    perm.name.starts_with("待命名")
        || perm
            .remark
            .as_deref()
            .is_some_and(|remark| remark.contains("占位权限点"))
}

fn parse_inspect_query(query: &RouteInspectQuery) -> Result<(String, String), SvcError> {
    if let Some(urn) = query.urn.as_deref().map(str::trim).filter(|urn| !urn.is_empty()) {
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

fn truncate(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn should_restore_urn(enabled: bool, manual_disabled: bool) -> bool {
    !enabled && !manual_disabled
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
    }

    #[test]
    fn 分组路径只接受斜杠分隔() {
        assert_eq!(
            parse_group_path("平台管理/外部服务路由/任务计划").expect("斜杠路径"),
            vec!["平台管理", "外部服务路由", "任务计划"]
        );
        for raw in ["", "  ", "/平台管理", "平台管理/", "平台管理//任务计划"] {
            assert!(parse_group_path(raw).is_err(), "非法路径必须拒绝：{raw:?}");
        }
    }

    #[test]
    fn 分组路径允许段内空格但仍拒绝空段与控制字符() {
        assert_eq!(
            parse_group_path("平台管理/系统配置/widget 数据").expect("目录中已存在含空格分组"),
            vec!["平台管理", "系统配置", "widget 数据"]
        );
        for raw in [
            "平台管理//widget 数据",
            "平台管理/系统配置/ widget 数据",
            "平台管理/系统配置 /widget 数据",
            "平台管理/系统配置/\u{7}widget 数据",
        ] {
            assert!(parse_group_path(raw).is_err(), "非法路径必须拒绝：{raw:?}");
        }
    }

    #[test]
    fn 非_authz_路由不要求分组_authz_必须有分组() {
        let authn = RoutePolicyEntry {
            method: "GET".to_string(),
            path: "/adm/dashboard/effective".to_string(),
            access_policy: AccessPolicy::Authn,
            group: None,
            note: None,
        };
        let route = normalize_declared_route(&authn, AccessPolicy::Authn).expect("authn 可无分组");
        assert!(route.group.is_none());

        let authz = RoutePolicyEntry {
            access_policy: AccessPolicy::Authz,
            ..authn
        };
        assert!(
            normalize_declared_route(&authz, AccessPolicy::Authz).is_err(),
            "authz 没有分组必须拒绝"
        );
    }

    #[test]
    fn 操作类型由方法与路径推导() {
        assert_eq!(op_type_for("DELETE", "/x"), "del");
        assert_eq!(op_type_for("PUT", "/x"), "modify");
        assert_eq!(op_type_for("POST", "/x/sync"), "sync");
        assert_eq!(op_type_for("POST", "/x/reorder"), "modify");
        assert_eq!(op_type_for("POST", "/x/reset-password"), "reset_password");
        assert_eq!(op_type_for("POST", "/x/unlock"), "unlock");
        assert_eq!(op_type_for("POST", "/x"), "add");
        assert_eq!(op_type_for("GET", "/x"), "query");
    }

    #[test]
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
        assert!(!path_matches_template("/jobx/job/123/detail", "/jobx/job/{id}"));
    }
}
