//! # 服务路由注册与权限点对账
//!
//! 服务（当前试点是 jobx-svr）在启动或构建期上报自己的真实路由清单，
//! adm 负责把「路由」翻译成「权限点」，并把结果做成网关可加载的快照。
//!
//! ## 规则
//!
//! * 上报即启用：新路由（同一 `svc + method + 路径形状` 没出现过）直接创建
//!   `enabled = true` 的完整权限点，名称/主体/操作类型/分组路径全部来自上报
//!   元数据（由服务路由宏在编译期生成），不建占位权限点。
//! * 权限点按上报的分组全路径逐级查找或创建分组，挂到叶子分组；已有分组复用。
//! * 元数据缺失或不合法 → 整份上报失败并明确报错，不静默降级。
//! * adm 自身也通过 [`AdmRouteRegistrySvc::setup_self_report`] 上报宏元数据，
//!   走内部函数而非 HTTP 自我调用；失败只留错误日志，不影响启动。
//! * 历史占位权限点（老版本上报建出来的 `enabled = false` + 「待命名」）不再沿用：
//!   下一次上报会把对应 URN 改挂到按上报元数据找到/新建的正式权限点，
//!   占位权限点自身保持停用、不再挡路；人工停用的权限点不在此列。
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
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use wheel_rs::time_utils::now_ms;

/// 网关鉴权模式，配置在网关侧；adm 只回给前端/运维看当前状态。
pub const MODE_OFF: &str = "off";
pub const MODE_AUDIT: &str = "audit";
pub const MODE_ENFORCE: &str = "enforce";

/// 网关快照 schema 版本。`2` = Redis 共享存储形态：数值版本号、`routes` 只含
/// `urn` + `enabled`、`userPerms` 是「用户 → URN 集合」、带 `checksum`。
/// 契约见 gatex 仓库 `doc/authz-snapshot-contract.md`，改结构必须同步改文档。
pub const AUTHZ_SNAPSHOT_SCHEMA_VERSION: u32 = 2;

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

/// 服务上报自动创建的权限点备注。
const ROUTE_PERM_REMARK: &str = "服务路由上报自动生成";

/// 老版本上报创建的占位权限点备注（用于识别并接管历史数据）。
const LEGACY_PLACEHOLDER_REMARK: &str = "占位权限点";

/// 老版本占位权限点的名称前缀。
const LEGACY_PLACEHOLDER_NAME_PREFIX: &str = "待命名";

/// 权限分组的根（平台管理）；上报的分组路径从这里开始逐级解析。
const PERM_GROUP_ROOT_CODE: &str = "001";

/// 分组路径最多 9 段：`tree_code` 每级 3 位、总长 30，根占 3 位。
const PERM_GROUP_MAX_SEGMENTS: usize = 9;

/// adm 自身上报使用的服务编码。
const ADM_SVC_CODE: &str = "adm-svr";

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
    /// 权限名称，由服务路由宏按「主体-操作」生成
    pub name: String,
    /// 权限主体（中文），由服务路由宏生成
    pub subject: String,
    /// 操作类型 code（query/add/modify/del/sync ...），由服务路由宏生成
    pub op_type: String,
    /// 权限点归属分组的全路径，由服务路由宏生成。
    ///
    /// 正式分隔符是 `/`；宏缺省给出的模块路径用 `::` 分隔，这里一并接受。
    pub group: String,
}

/// 校验并归一化后的一条上报路由
#[derive(Debug, Clone)]
struct NormalizedRoute {
    method: String,
    template: String,
    name: String,
    subject: String,
    op_type: String,
    /// 归一化后的分组路径（`/` 分隔，逐级名称）
    group: Vec<String>,
}

/// # 对账结果
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteReportResult {
    pub svc_code: String,
    /// 新登记的路由数（权限点按需创建或复用，均为启用态）
    pub created: usize,
    /// 已存在且模板未变的路由数
    pub unchanged: usize,
    /// 模板变更、待人工确认的路由数
    pub pending_confirm: usize,
    /// 本次上报里消失、标为 stale 的路由数
    pub stale: usize,
}

/// # 网关快照（唯一契约）
///
/// 结构与 Redis key 规则见 gatex 仓库 `doc/authz-snapshot-contract.md`。
/// `user_perms` 已经把「用户 → 启用中角色 → 启用中权限点」展开，网关每请求只做一次
/// 集合包含判断，不再查库、不再做多级关联。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteSnapshot {
    /// 快照 schema 版本
    pub schema_version: u32,
    /// 单调递增版本号（由写入方从 Redis `INCR` 分配）
    pub version: u64,
    /// 生成时间（Unix 毫秒）
    pub generated_at: i64,
    /// 路由清单
    pub routes: Vec<RouteSnapshotItem>,
    /// 用户 ID（字符串）→ 启用中的 URN 集合
    pub user_perms: BTreeMap<String, Vec<String>>,
    /// SHA-256（小写十六进制），覆盖除本字段外的全部字段
    pub checksum: String,
}

/// 快照里的一条路由：URN 即 `METHOD:/路径模板`，加启用状态
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteSnapshotItem {
    pub urn: String,
    pub enabled: bool,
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
///
/// 支持两种问法：
/// * `urn=GET:/jobx/job/{id}`（任意路径/模板，优先使用）
/// * `method=GET&path=/jobx/job/123`（按真实路径匹配已上报的模板）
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
///
/// 网关侧只说「未注册」；「已上报但被停用」与「根本没上报」的区分由这里提供。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteInspectResult {
    /// 归一化后的查询串：`METHOD:path`
    pub query: String,
    /// `enabled` / `disabled` / `unreported`
    pub status: String,
    /// 细分原因：`ok` / `urn_disabled` / `urn_manually_disabled` / `urn_missing` /
    /// `perm_disabled` / `perm_missing` / `stale` / `unreported`
    pub reason: String,
    pub svc_code: Option<String>,
    /// 命中的路由模板（未上报时为空）
    pub template: Option<String>,
    /// 路由注册状态：`active` / `pending_confirm` / `stale` / `unreported`
    pub route_state: Option<String>,
    pub perm_id: Option<robotech::api::U64>,
    pub perm_name: Option<String>,
    pub perm_enabled: Option<bool>,
    pub urn_enabled: Option<bool>,
    pub urn_manual_disabled: Option<bool>,
}

/// # 路由注册服务
pub struct AdmRouteRegistrySvc;

impl AdmRouteRegistrySvc {
    /// # 上报并对账（进程内入口）
    ///
    /// 负责事务边界与网关推送；真正的对账逻辑在 [`Self::report_in_tx`]。
    #[allow(clippy::result_large_err)]
    pub async fn report(dto: RouteReportDto) -> Result<RouteReportResult, SvcError> {
        let db = get_db_conn()?;
        let tx = begin_transaction(db.as_ref()).await?;
        let result = Self::report_in_tx(&tx, dto).await?;
        commit_transaction(tx).await?;
        // 推送触发：本次对账可能改了路由/URN，通知网关立即重载；失败靠轮询兜底。
        crate::utils::publish_authz_snapshot("路由清单对账");
        Ok(result)
    }

    /// # 上报并对账（事务内）
    ///
    /// 一个服务一次上报完整清单；只有本次清单里的路由会被刷新 `last_seen`，
    /// 其余同 `svc_code` 的旧记录标 `stale`。同一份清单重复上报结果一致。
    #[allow(clippy::result_large_err)]
    #[doc(hidden)]
    pub async fn report_in_tx(
        tx: &sea_orm::DatabaseTransaction,
        dto: RouteReportDto,
    ) -> Result<RouteReportResult, SvcError> {
        let svc_code = dto.svc_code.trim();
        if svc_code.is_empty() || svc_code.chars().count() > 50 {
            return Err(SvcError::NotFound("svcCode 不能为空且不超过 50 字符".to_string()));
        }
        let mut routes = Vec::with_capacity(dto.routes.len());
        let mut seen = HashSet::new();
        for route in &dto.routes {
            let normalized = normalize_report_route(route)?;
            if !seen.insert((normalized.method.clone(), normalized.template.clone())) {
                return Err(SvcError::NotFound(format!(
                    "路由清单重复：{} {}；全量上报不允许重复，整份上报已拒绝",
                    normalized.method, normalized.template
                )));
            }
            routes.push(normalized);
        }

        let now = now_ms() as i64;
        let version_hash = truncate(&dto.version_hash, 64);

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
        let mut unchanged = 0usize;
        let mut pending_confirm = 0usize;

        for route in &routes {
            let shape = route_shape(&route.template);
            match by_shape.remove(&(route.method.clone(), shape.clone())) {
                Some(row) => {
                    let same_template = row.path_template == route.template;
                    let mut active: adm_route_registry::ActiveModel = row.into();
                    active.last_seen_ms = Set(now);
                    active.version_hash = Set(version_hash.clone());
                    active.updater_id = Set(0);
                    active.update_ms = Set(now);
                    if same_template {
                        active.state = Set("active".to_string());
                        active.reported_template = Set(None);
                        // 存量数据可能还挂在历史占位权限点上：重放一次解析，
                        // 把 URN 和路由改挂到上报元数据对应的正式权限点。
                        let perm_id = Self::ensure_perm(tx, route, now).await?;
                        active.perm_id = Set(Some(perm_id));
                        unchanged += 1;
                    } else {
                        // 模板变更只登记待确认，确认前仍用旧权限点、不换 URN。
                        active.state = Set("pending_confirm".to_string());
                        active.reported_template = Set(Some(route.template.clone()));
                        pending_confirm += 1;
                    }
                    active.update(tx).await.map_err(DaoError::parse_db_err)?;
                }
                None => {
                    let perm_id = Self::ensure_perm(tx, route, now).await?;
                    let id = Self::next_id()?;
                    let active = adm_route_registry::ActiveModel {
                        id: Set(id),
                        svc_code: Set(svc_code.to_string()),
                        method: Set(route.method.clone()),
                        route_shape: Set(shape),
                        path_template: Set(route.template.clone()),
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
                    active.insert(tx).await.map_err(DaoError::parse_db_err)?;
                    created += 1;
                }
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
            active.update(tx).await.map_err(DaoError::parse_db_err)?;
            if let Some(urn_row) = adm_perm_urn::Entity::find()
                .filter(adm_perm_urn::Column::Urn.eq(&urn))
                .one(tx)
                .await
                .map_err(DaoError::parse_db_err)?
                && urn_row.enabled
            {
                let mut urn_active: adm_perm_urn::ActiveModel = urn_row.into();
                urn_active.enabled = Set(false);
                urn_active.update_ms = Set(now);
                urn_active
                    .update(tx)
                    .await
                    .map_err(DaoError::parse_db_err)?;
            }
            stale += 1;
        }

        Ok(RouteReportResult {
            svc_code: svc_code.to_string(),
            created,
            unchanged,
            pending_confirm,
            stale,
        })
    }

    /// # adm 自身路由上报
    ///
    /// 与外部服务走同一条对账链路，但直接调用内部函数，不经过 HTTP 自我调用。
    /// 幂等：同一份路由清单重复上报不会重复建分组/权限点。失败只记错误日志，
    /// 不影响启动。
    pub fn setup_self_report() {
        tokio::spawn(async move {
            let metas = robotech::web::collect_route_metas();
            if metas.is_empty() {
                tracing::error!(
                    svc = ADM_SVC_CODE,
                    "未收集到路由元数据，跳过 adm 自身上报；请检查路由宏注册"
                );
                return;
            }
            let dto = RouteReportDto {
                svc_code: ADM_SVC_CODE.to_string(),
                version_hash: robotech::web::route_metas_version_hash(&metas),
                routes: metas
                    .iter()
                    .map(|meta| RouteTemplateDto {
                        method: meta.method.to_string(),
                        template: meta.template.to_string(),
                        name: meta.name.to_string(),
                        subject: meta.subject.to_string(),
                        op_type: meta.op_type.to_string(),
                        group: meta.group.to_string(),
                    })
                    .collect(),
            };
            match Self::report(dto).await {
                Ok(result) => tracing::info!(
                    svc = ADM_SVC_CODE,
                    routes = metas.len(),
                    created = result.created,
                    unchanged = result.unchanged,
                    "adm 自身路由上报完成"
                ),
                Err(error) => tracing::error!(
                    svc = ADM_SVC_CODE,
                    %error,
                    "adm 自身路由上报失败；路由未对账，权限点可能缺失，需检查数据库或上报日志"
                ),
            }
        });
    }

    /// # 生成网关快照
    ///
    /// `version` 由唯一写入方（见 `utils::adm_authz_snapshot`）从 Redis `INCR`
    /// 分配后传入，保证单调递增。只返回「事实」：路由 → 权限点，以及
    /// 用户 → 启用中权限点。是否拦截由网关按自己的 `off / audit / enforce`
    /// 模式决定。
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

        // URN 是网关判权的唯一依据：先按权限点把启用中的 URN 归组，
        // 再把「用户 → 角色 → 权限点」展开成「用户 → URN 集合」。
        // 同时记录每条 URN 的启用状态，供快照标记「已停用」路由。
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
            // 服务已删除的路由不再下发；网关只对现存路由做判定。
            if row.state == "stale" {
                continue;
            }
            let Some(perm_id) = row.perm_id else {
                continue;
            };
            // 停用的权限点 / URN 不下发：网关命中时统一按「路径未注册」处理；
            // 「已上报但被停用」与「从未上报」的区分由管理面 inspect 接口提供。
            let Some(perm) = perm_map.get(&perm_id) else {
                continue;
            };
            let urn = format!("{}:{}", row.method, row.path_template);
            let urn_on = urn_enabled.get(&urn).copied().unwrap_or(false);
            if !perm.enabled || !urn_on {
                continue;
            }
            routes.push(RouteSnapshotItem {
                urn,
                enabled: true,
            });
        }

        let mut snapshot = RouteSnapshot {
            schema_version: AUTHZ_SNAPSHOT_SCHEMA_VERSION,
            version,
            generated_at: now,
            routes,
            user_perms,
            checksum: String::new(),
        };
        snapshot.checksum = snapshot.compute_checksum()?;
        Ok(snapshot)
    }

    /// # 管理面查询：某条路径 / URN 的注册与启用情况
    ///
    /// 网关只回答「未注册」；这里回答「已上报但被停用」还是「根本没上报」，
    /// 并给出停用发生在哪一层（路由 stale / URN 停用 / 权限点停用）。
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
        // 精确模板优先；否则取更长的模板，避免 `/{id}` 抢在 `/list` 前面。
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
            perm_id: row.perm_id.map(robotech::api::U64::from),
            perm_name: perm.as_ref().map(|perm| perm.name.clone()),
            perm_enabled: perm.as_ref().map(|perm| perm.enabled),
            urn_enabled: urn_row.as_ref().map(|urn_row| urn_row.enabled),
            urn_manual_disabled: urn_row.as_ref().map(|urn_row| urn_row.manual_disabled),
        })
    }

    /// # 确保权限点存在（上报即启用）
    ///
    /// * URN 已存在且权限点正常 → 直接复用。
    /// * URN 已存在但权限点还是历史占位 → 不再沿用，改挂到按本次上报的
    ///   `(主体, 操作类型)` 找到/新建的正式权限点（`enabled = true`）。
    /// * URN 不存在 → 先按 `(主体, 操作类型)` 复用已有权限点，没有才新建
    ///   `enabled = true` 的完整权限点。
    ///
    /// 人工停用的权限点不会被上报改写：既不改 `enabled`，也不改名称/主体。
    /// 权限与 URN 是 1:N，同一服务的同一类操作共用一条权限。
    #[allow(clippy::result_large_err)]
    async fn ensure_perm(
        tx: &sea_orm::DatabaseTransaction,
        route: &NormalizedRoute,
        now: i64,
    ) -> Result<i64, SvcError> {
        let urn = format!("{}:{}", route.method, route.template);
        // 同一 URN 的并发上报串行化：后到的事务等前一个提交后再查，避免
        // 两边同时看不到记录、各建一套分组/权限，最后撞唯一约束失败。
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
                    // 历史占位权限点不再沿用：按本次上报的 (分组, 主体, 操作类型)
                    // 找或建正式权限点，并把这条 URN 改挂过去。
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
                // 路由在上一次对账里被标 stale 时，对应 URN 会被停用；服务重新
                // 上报同一路由时可以恢复。但人工停用的 URN 绝不能由上报覆盖，
                // 只能到权限编辑页人工再启用。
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
        Ok(perm_id)
    }

    /// 复用 `(分组, 主体, 操作类型)` 的权限点；没有才按上报元数据新建（启用）。
    ///
    /// 权限点的身份包含分组归属：同名权限点在不同分组下互不影响。复用路径下
    /// 即使权限点已停用也不启用——那可能是人工停用，上报不得覆盖；已有权限点
    /// 的名称同样保持原样。
    #[allow(clippy::result_large_err)]
    async fn find_or_create_perm(
        tx: &sea_orm::DatabaseTransaction,
        route: &NormalizedRoute,
        now: i64,
    ) -> Result<i64, SvcError> {
        let leaf_group_id = Self::ensure_group_path(tx, &route.group, now).await?;
        if let Some(existing) = Self::find_perm(tx, route, leaf_group_id).await? {
            return Ok(existing.id);
        }
        let id = Self::next_id()?;
        adm_perm::ActiveModel {
            id: Set(id),
            group_id: Set(leaf_group_id),
            subject: Set(route.subject.clone()),
            op_type_code: Set(route.op_type.clone()),
            name: Set(route.name.clone()),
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
        route: &NormalizedRoute,
        group_id: i64,
    ) -> Result<Option<adm_perm::Model>, SvcError> {
        Ok(adm_perm::Entity::find()
            .filter(adm_perm::Column::GroupId.eq(group_id))
            .filter(adm_perm::Column::Subject.eq(&route.subject))
            .filter(adm_perm::Column::OpTypeCode.eq(&route.op_type))
            .one(tx)
            .await
            .map_err(DaoError::parse_db_err)?)
    }

    /// 按上报的分组全路径逐级查找或创建分组，返回叶子分组 ID。
    ///
    /// 路径从权限根（`001` 平台管理）下开始；同名分组直接复用，不重复创建。
    #[allow(clippy::result_large_err)]
    async fn ensure_group_path(
        tx: &sea_orm::DatabaseTransaction,
        path: &[String],
        now: i64,
    ) -> Result<i64, SvcError> {
        let root = adm_perm_group::Entity::find()
            .filter(adm_perm_group::Column::TreeCode.eq(PERM_GROUP_ROOT_CODE))
            .one(tx)
            .await
            .map_err(DaoError::parse_db_err)?
            .ok_or_else(|| {
                SvcError::NotFound(format!(
                    "权限根分组 {PERM_GROUP_ROOT_CODE} 不存在，无法创建分组路径 {}",
                    path.join("/")
                ))
            })?;
        let mut parent_code = root.tree_code;
        let mut leaf_id = root.id;
        for name in path {
            let (id, code) = Self::ensure_group(tx, &parent_code, name, name, now).await?;
            parent_code = code;
            leaf_id = id;
        }
        Ok(leaf_id)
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

/// 解析并校验分组全路径。
///
/// 正式分隔符是 `/`；路由宏缺省给出的模块路径用 `::`，这里一并接受。
/// 返回逐级分组名（已确认非空、长度与层级合法），供 adm 逐级查找/创建。
fn parse_group_path(raw: &str) -> Result<Vec<String>, SvcError> {
    let normalized = raw.trim().replace("::", "/");
    if normalized.is_empty() {
        return Err(SvcError::NotFound(
            "分组路径缺失；上报必须携带路由宏生成的分组全路径，整份上报已拒绝".to_string(),
        ));
    }
    if normalized.starts_with('/') || normalized.ends_with('/') {
        return Err(SvcError::NotFound(format!(
            "分组路径不能以分隔符开头或结尾: {raw:?}；整份上报已拒绝"
        )));
    }
    if normalized.contains(':') {
        return Err(SvcError::NotFound(format!(
            "分组路径只能使用 / 或模块路径的 :: 分隔: {raw:?}；整份上报已拒绝"
        )));
    }
    let segments: Vec<String> = normalized.split('/').map(str::to_string).collect();
    if segments
        .iter()
        .any(|segment| segment.is_empty() || segment.trim() != segment)
    {
        return Err(SvcError::NotFound(format!(
            "分组路径存在空段或首尾空白: {raw:?}；整份上报已拒绝"
        )));
    }
    if segments.len() > PERM_GROUP_MAX_SEGMENTS {
        return Err(SvcError::NotFound(format!(
            "分组路径最多 {PERM_GROUP_MAX_SEGMENTS} 级: {raw:?}；整份上报已拒绝"
        )));
    }
    if let Some(segment) = segments.iter().find(|segment| {
        segment.chars().count() > 50
            || segment
                .chars()
                .any(|c| c.is_control() || c.is_whitespace())
    }) {
        return Err(SvcError::NotFound(format!(
            "分组路径的每一级必须为 1..=50 字符且不含空白/控制字符: {segment:?}；整份上报已拒绝"
        )));
    }
    Ok(segments)
}

/// 老版本上报创建的占位权限点：名称以「待命名」开头，或备注含「占位权限点」。
fn is_placeholder_perm(perm: &adm_perm::Model) -> bool {
    perm.name.starts_with(LEGACY_PLACEHOLDER_NAME_PREFIX)
        || perm
            .remark
            .as_deref()
            .is_some_and(|remark| remark.contains(LEGACY_PLACEHOLDER_REMARK))
}

/// 校验并归一化一条上报路由。
///
/// 名称/主体/操作类型必须由服务路由宏在编译期生成；缺失、超长或不在闭集内
/// 都直接返回错误，由 `report` 整份拒绝，不静默建占位权限。
fn normalize_report_route(route: &RouteTemplateDto) -> Result<NormalizedRoute, SvcError> {
    let method = route.method.trim().to_ascii_uppercase();
    let template = route.template.trim().to_string();
    validate_route(&method, &template)?;

    let name = route.name.trim();
    if name.is_empty() || name.chars().count() > 50 {
        return Err(SvcError::NotFound(format!(
            "路由 {method}:{template} 的名称缺失或超过 50 字符；上报必须携带路由宏生成的名称，整份上报已拒绝"
        )));
    }
    let subject = route.subject.trim();
    if subject.is_empty() || subject.chars().count() > 50 {
        return Err(SvcError::NotFound(format!(
            "路由 {method}:{template} 的主体缺失或超过 50 字符；上报必须携带路由宏生成的主体，整份上报已拒绝"
        )));
    }
    let op_type = route.op_type.trim();
    if !ROUTE_OP_TYPES.contains(&op_type) {
        return Err(SvcError::NotFound(format!(
            "路由 {method}:{template} 的操作类型 {op_type:?} 不在允许集合 {ROUTE_OP_TYPES:?} 内；整份上报已拒绝"
        )));
    }
    let group = parse_group_path(&route.group)?;

    Ok(NormalizedRoute {
        method,
        template,
        name: name.to_string(),
        subject: subject.to_string(),
        op_type: op_type.to_string(),
        group,
    })
}

/// 解析管理面查询：`urn` 优先，否则用 `method + path`。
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

/// 真实路径是否命中某个路由模板：参数段匹配一段，尾部 `*` / `{*path}` 匹配剩余。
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

/// 服务上报时是否自动恢复某条 URN。
///
/// 只有「已停用且不是人工停用」的 URN（stale 对账自动停用）才能被上报恢复；
/// 人工停用只能人工启用，上报不得覆盖。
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
        assert_eq!(route_shape("/files/*"), "/files/*");
    }

    #[test]
    fn 分组路径支持斜杠和模块路径分隔符() {
        assert_eq!(
            parse_group_path("外部服务路由/任务调度/任务计划").expect("斜杠路径"),
            vec!["外部服务路由", "任务调度", "任务计划"]
        );
        // 宏缺省给的是模块路径，`::` 与 `/` 等价。
        assert_eq!(
            parse_group_path("jobx_svr::web::router::jobx_job_router").expect("模块路径"),
            vec!["jobx_svr", "web", "router", "jobx_job_router"]
        );
    }

    #[test]
    fn 分组路径非法时拒绝() {
        let long_segment = "单".repeat(51);
        for raw in [
            "",
            "  ",
            "/外部服务路由",
            "外部服务路由/",
            "外部服务路由//任务计划",
            "外部服务路由/任务 计划",
            "外部服务路由/任务:计划",
            long_segment.as_str(),
        ] {
            assert!(
                parse_group_path(raw).is_err(),
                "非法分组路径必须被拒绝：{raw:?}"
            );
        }

        let too_deep = vec!["级"; PERM_GROUP_MAX_SEGMENTS + 1].join("/");
        assert!(parse_group_path(&too_deep).is_err());
    }

    #[test]
    fn 上报元数据缺失时整份拒绝() {
        let ok = RouteTemplateDto {
            method: "get".to_string(),
            template: "/jobx/job/{id}".to_string(),
            name: "任务计划-查询".to_string(),
            subject: "任务计划".to_string(),
            op_type: "query".to_string(),
            group: "外部服务路由/任务调度/任务计划".to_string(),
        };
        let route = normalize_report_route(&ok).expect("合法元数据应通过");
        assert_eq!(route.method, "GET");
        assert_eq!(route.subject, "任务计划");
        assert_eq!(route.op_type, "query");
        assert_eq!(route.group, vec!["外部服务路由", "任务调度", "任务计划"]);

        for broken in [
            RouteTemplateDto { name: String::new(), ..ok.clone() },
            RouteTemplateDto { subject: "  ".to_string(), ..ok.clone() },
            RouteTemplateDto { op_type: String::new(), ..ok.clone() },
            RouteTemplateDto { op_type: "banana".to_string(), ..ok.clone() },
            RouteTemplateDto { name: "名".repeat(51), ..ok.clone() },
            RouteTemplateDto { group: String::new(), ..ok.clone() },
            RouteTemplateDto { group: "/外部服务路由".to_string(), ..ok.clone() },
            RouteTemplateDto { group: "外部服务路由//任务计划".to_string(), ..ok.clone() },
        ] {
            assert!(
                normalize_report_route(&broken).is_err(),
                "元数据缺失/非法必须整份上报失败：{broken:?}"
            );
        }
    }

    #[test]
    fn 上报缺少分组路径时反序列化失败() {
        let json = serde_json::json!({
            "method": "GET",
            "template": "/jobx/job/{id}",
            "name": "任务计划-查询",
            "subject": "任务计划",
            "opType": "query"
        });
        assert!(
            serde_json::from_value::<RouteTemplateDto>(json).is_err(),
            "缺少 group 的路由不得反序列化成功"
        );
    }

    #[test]
    fn 历史占位权限点可被识别() {
        let mut perm = adm_perm::Model::default();
        perm.name = "待命名 jobx-svr GET /jobx/job".to_string();
        assert!(is_placeholder_perm(&perm));

        perm.name = "任务计划-查询".to_string();
        perm.remark = Some("服务路由自动生成的占位权限点，确认后改名并启用".to_string());
        assert!(is_placeholder_perm(&perm));

        perm.remark = Some(ROUTE_PERM_REMARK.to_string());
        assert!(!is_placeholder_perm(&perm));
    }

    #[test]
    fn inspect_优先使用_urn_并兼容_method_path() {
        let by_urn = RouteInspectQuery {
            urn: Some("get:/jobx/job/123".to_string()),
            method: Some("POST".to_string()),
            path: Some("/ignored".to_string()),
        };
        assert_eq!(
            parse_inspect_query(&by_urn).expect("URN 应可解析"),
            ("GET".to_string(), "/jobx/job/123".to_string())
        );

        let by_path = RouteInspectQuery {
            urn: None,
            method: Some("post".to_string()),
            path: Some("/jobx/job".to_string()),
        };
        assert_eq!(
            parse_inspect_query(&by_path).expect("method+path 应可解析"),
            ("POST".to_string(), "/jobx/job".to_string())
        );

        let missing = RouteInspectQuery {
            urn: None,
            method: Some("GET".to_string()),
            path: None,
        };
        assert!(parse_inspect_query(&missing).is_err());
    }

    #[test]
    fn 真实路径可匹配路由模板() {
        assert!(path_matches_template("/jobx/job/123", "/jobx/job/{id}"));
        assert!(path_matches_template("/jobx/job/list", "/jobx/job/{id}"));
        assert!(path_matches_template("/jobx/job/list", "/jobx/job/list"));
        assert!(path_matches_template("/files/a/b/c", "/files/{*path}"));
        assert!(path_matches_template("/files/a/b/c", "/files/*"));
        assert!(!path_matches_template("/jobx/job/123/detail", "/jobx/job/{id}"));
        assert!(!path_matches_template("/jobx/task/123", "/jobx/job/{id}"));
    }

    #[test]
    fn rejects_obviously_bad_routes() {
        assert!(validate_route("GET", "/jobx/job").is_ok());
        assert!(validate_route("", "/jobx/job").is_err());
        assert!(validate_route("GET", "jobx/job").is_err());
        assert!(validate_route("GET", "/jobx/{}").is_err());
    }

    #[test]
    fn 人工停用的_urn_不能被服务上报恢复() {
        // 人工停用：enabled=false 且 manual_disabled=true → 上报不得启用
        assert!(!should_restore_urn(false, true));
        // stale 对账自动停用：manual_disabled=false → 上报可以恢复
        assert!(should_restore_urn(false, false));
        // 已启用：无需恢复
        assert!(!should_restore_urn(true, false));
        assert!(!should_restore_urn(true, true));
    }

    #[test]
    fn 快照契约是数值版本_urn_集合且带校验和() {
        let mut snapshot = RouteSnapshot {
            schema_version: AUTHZ_SNAPSHOT_SCHEMA_VERSION,
            version: 42,
            generated_at: 0,
            routes: vec![RouteSnapshotItem {
                urn: "GET:/jobx/job/{id}".to_string(),
                enabled: true,
            }],
            user_perms: std::collections::BTreeMap::from([(
                "u1".to_string(),
                vec!["GET:/jobx/job/{id}".to_string()],
            )]),
            checksum: String::new(),
        };
        snapshot.checksum = snapshot.compute_checksum().expect("校验和应可计算");

        let value = serde_json::to_value(&snapshot).expect("快照应可序列化");
        assert_eq!(value["schemaVersion"], AUTHZ_SNAPSHOT_SCHEMA_VERSION);
        assert_eq!(value["version"], 42, "版本号是数值而非字符串");
        assert_eq!(value["userPerms"]["u1"][0], "GET:/jobx/job/{id}");
        assert_eq!(value["routes"][0]["urn"], "GET:/jobx/job/{id}");
        assert_eq!(value["routes"][0]["enabled"], true);
        assert!(
            value["routes"][0].get("permId").is_none(),
            "快照不再下发 permId"
        );
        assert_eq!(
            value["checksum"].as_str().map(str::len),
            Some(64),
            "SHA-256 小写十六进制"
        );

        // 篡改任一字段都应改变校验和
        let mut tampered = snapshot.clone();
        tampered.version = 43;
        assert_ne!(tampered.compute_checksum().unwrap(), snapshot.checksum);
    }
}
