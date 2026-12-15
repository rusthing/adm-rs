//! 应用访问认证配置与凭证服务。
//!
//! 这是唯一允许读写第三方凭证明文/密文的业务边界：
//! - 管理端与个人端只拿状态 VO；
//! - 写入时空秘密表示保留，清除必须显式调用；
//! - gatex 内部解析走独立方法，并在调用前完成服务认证与应用可见性校验。

use crate::dto::{
    AdmAppAuthConfigSaveDto, AdmPersonalCredentialSaveDto, AdmSharedCredentialSaveDto,
};
use crate::mo::{adm_app, adm_app_auth, adm_app_shared_credential, adm_user_app_credential};
use crate::utils::{CredentialCipher, CredentialOwner};
use crate::vo::{
    AdmAppAuthStatusVo, AdmAppBindingVo, AdmLegacyPersonalCredentialVo, AdmResolvedCredentialVo,
};
use anyhow::Context;
use robotech::api::U64;
use robotech::dao::DaoError;
use robotech::db::get_db_conn;
use robotech::svc::SvcError;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, ExprTrait, QueryFilter,
    QuerySelect, TransactionTrait,
};
use std::sync::OnceLock;
use wheel_rs::time_utils::now_ms;

const PURPOSE: &str = "secret";
const ADAPTERS: &[&str] = &[
    "none",
    "static-header",
    "basic",
    "bearer",
    "consul-token",
    "node-red",
    "dbx-session",
    "adminer-form",
    "powerjob-app",
    "magic-token",
    "redis-insight",
];

/// 已在数据库 CHECK 中登记、但 gatex 运行时尚未提供安全会话实现的适配器。
/// 允许读取旧行，但禁止新配置，避免“管理面可保存、发布后运行时 502”。
const RUNTIME_UNSUPPORTED_ADAPTERS: &[&str] = &["powerjob-app", "redis-insight"];

static CIPHER: OnceLock<CredentialCipher> = OnceLock::new();

fn cipher() -> Result<&'static CredentialCipher, SvcError> {
    if let Some(cipher) = CIPHER.get() {
        return Ok(cipher);
    }
    let cipher = CredentialCipher::from_env()
        .map_err(|e| SvcError::Runtime(anyhow::anyhow!("应用凭证加密未配置或配置无效: {e}")))?;
    Ok(CIPHER.get_or_init(|| cipher))
}

fn db_error(error: sea_orm::DbErr) -> SvcError {
    SvcError::Dao(DaoError::parse_db_err(error))
}

/// 用户可修正的配置/权限拒绝。控制器只透传这类明确的业务消息；
/// 加密、数据库和内部连接异常仍按 Runtime 脱敏。
fn bad_request(message: impl Into<String>) -> SvcError {
    SvcError::Validation(
        validator::ValidationError::new("app_access_rejected").with_message(message.into().into()),
    )
}

fn credential_write_conflict() -> SvcError {
    bad_request("凭证已被其他操作修改，请刷新后重试")
}

/// 凭证更新必须在应用父行锁内重新读取并执行。仅用 credential_version
/// 条件更新不足以处理“首次插入与清除并发”，父行锁让这些操作串行化。
async fn lock_credential_parent(
    tx: &sea_orm::DatabaseTransaction,
    app_id: i64,
) -> Result<i64, SvcError> {
    let _app = adm_app::Entity::find()
        .filter(adm_app::Column::Id.eq(app_id))
        .lock_exclusive()
        .one(tx)
        .await
        .map_err(db_error)?;
    // 与 save_config 使用同一把策略行锁，避免两个事务交叉推进
    // credential_version/update_ms 或把配置时间戳写回较小值。
    let auth = adm_app_auth::Entity::find()
        .filter(adm_app_auth::Column::AppId.eq(app_id))
        .lock_exclusive()
        .one(tx)
        .await
        .map_err(db_error)?;
    Ok(auth.map(|row| row.update_ms).unwrap_or(0))
}

/// 凭证行的乐观锁基线：(行 ID, 行版本)。未创建时为 (0, 0)。
/// ID 用于区分“删除后重新插入、版本又从 1 开始”的 ABA。
type CredentialRowBaseline = (i64, i64);

fn credential_row_baseline(id: Option<i64>, version: Option<i64>) -> CredentialRowBaseline {
    (id.unwrap_or(0), version.unwrap_or(0))
}

async fn shared_credential_row_snapshot(
    db: &impl sea_orm::ConnectionTrait,
    app_id: i64,
) -> Result<CredentialRowBaseline, SvcError> {
    let row = adm_app_shared_credential::Entity::find()
        .filter(adm_app_shared_credential::Column::AppId.eq(app_id))
        .one(db)
        .await
        .map_err(db_error)?;
    Ok(credential_row_baseline(
        row.as_ref().map(|row| row.id),
        row.as_ref().map(|row| row.credential_version),
    ))
}

async fn personal_credential_row_snapshot(
    db: &impl sea_orm::ConnectionTrait,
    app_id: i64,
    user_id: i64,
) -> Result<CredentialRowBaseline, SvcError> {
    let row = adm_user_app_credential::Entity::find()
        .filter(adm_user_app_credential::Column::AppId.eq(app_id))
        .filter(adm_user_app_credential::Column::UserId.eq(user_id))
        .one(db)
        .await
        .map_err(db_error)?;
    Ok(credential_row_baseline(
        row.as_ref().map(|row| row.id),
        row.as_ref().map(|row| row.credential_version),
    ))
}

fn credential_write_baseline_matches(
    expected_id: Option<U64>,
    expected_version: Option<U64>,
    request_snapshot: CredentialRowBaseline,
    locked: CredentialRowBaseline,
) -> bool {
    // 缺失基线的旧客户端不能绕过“基于已读页面”的并发保护。
    expected_id.is_some_and(|v| v.0 as i64 == locked.0)
        && expected_version.is_some_and(|v| v.0 as i64 == locked.1)
        && request_snapshot == locked
}

fn check_credential_write_baseline(
    expected_id: Option<U64>,
    expected_version: Option<U64>,
    request_snapshot: CredentialRowBaseline,
    locked: CredentialRowBaseline,
) -> Result<(), SvcError> {
    if credential_write_baseline_matches(expected_id, expected_version, request_snapshot, locked) {
        return Ok(());
    }
    // 返回错误后调用方的 `?` 会提前返回并 Drop 事务；SeaORM 对未 commit
    // 的事务执行回滚，因此冲突前的任何写入都不会部分提交。
    Err(credential_write_conflict())
}

fn next_policy_time(now: i64, auth_update_ms: i64) -> i64 {
    std::cmp::max(
        std::cmp::max(now.saturating_add(1), now_ms() as i64),
        auth_update_ms.saturating_add(1),
    )
}

/// `previous` 是数据库中的旧适配器。旧行即使运行时未开放，也必须允许管理员
/// 原样保存其他开关；只有新增配置或把适配器改成未实现值才拒绝。
fn validate_adapter_change(adapter: &str, previous: Option<&str>) -> Result<(), SvcError> {
    if !ADAPTERS.contains(&adapter) {
        return Err(bad_request(format!("不支持的应用认证适配器: {adapter}")));
    }
    if RUNTIME_UNSUPPORTED_ADAPTERS.contains(&adapter) && previous != Some(adapter) {
        return Err(bad_request(format!(
            "应用认证适配器 {adapter} 尚未在网关开放，请选择 none 或已支持的适配器"
        )));
    }
    Ok(())
}

fn validate_open_mode(mode: &str) -> Result<(), SvcError> {
    if matches!(mode, "iframe" | "external") {
        Ok(())
    } else {
        Err(bad_request("打开方式只能是 iframe 或 external"))
    }
}

fn validate_config_json(raw: &Option<String>) -> Result<(), SvcError> {
    if let Some(text) = raw.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|_| bad_request("适配器参数必须是合法 JSON"))?;
        if !value.is_object() {
            return Err(bad_request("适配器参数必须是 JSON 对象"));
        }
        if let Some(header_name) = value.get("headerName").and_then(|item| item.as_str()) {
            let name = header_name.trim().to_ascii_lowercase();
            if matches!(name.as_str(), "x-user-id" | "x-session-id") {
                return Err(bad_request("身份头不能作为第三方凭证请求头"));
            }
        }
        let flattened = text.to_ascii_lowercase();
        for key in ["password", "secret", "token", "cookie", "authorization"] {
            if flattened.contains(&format!("\"{key}\"")) {
                return Err(bad_request(format!(
                    "适配器参数 {key} 属于秘密字段，不能写入 config_json"
                )));
            }
        }
    }
    Ok(())
}

async fn require_management_urn(urn: &str) -> Result<(), SvcError> {
    // 不能只依赖网关/authz 全局模式：off/audit 下中间件会放行。凭证管理属于
    // 高风险操作，即使全局只记录不拦截，也必须在这里独立校验启用中的权限绑定。
    if !crate::svc::AdmRoleSvc::current_has_urn(urn).await? {
        return Err(SvcError::Runtime(anyhow::Error::new(
            AccessManagementForbidden,
        )));
    }
    Ok(())
}

fn ensure_existing_secret_usable(
    enabled: bool,
    ciphertext: &str,
    nonce: &str,
    message: &str,
) -> Result<(), SvcError> {
    if !enabled || ciphertext.is_empty() || nonce.is_empty() {
        return Err(bad_request(message));
    }
    Ok(())
}

async fn app_by_id(
    db: &sea_orm::DatabaseConnection,
    app_id: i64,
) -> Result<adm_app::Model, SvcError> {
    adm_app::Entity::find_by_id(app_id)
        .one(db)
        .await
        .map_err(db_error)?
        .ok_or_else(|| SvcError::NotFound(format!("应用 {app_id} 不存在")))
}

/// 个人自助接口与内部解析共用的应用可见性校验。
/// `None` 表示不受限；`Some` 即使为空也必须拒绝，不能退化成全量可见。
fn ensure_app_visible(scope: &crate::svc::AdmScopeCtx, app_id: i64) -> Result<(), SvcError> {
    let visible = app_is_visible(scope.sets.app_ids.as_deref(), app_id);
    if visible {
        Ok(())
    } else {
        Err(bad_request("当前用户无权使用该应用"))
    }
}

fn app_is_visible(app_ids: Option<&[i64]>, app_id: i64) -> bool {
    app_ids.is_none_or(|ids| ids.contains(&app_id))
}

fn delete_personal_for_user(
    app_id: u64,
    user_id: u64,
) -> sea_orm::DeleteMany<adm_user_app_credential::Entity> {
    adm_user_app_credential::Entity::delete_many()
        .filter(adm_user_app_credential::Column::AppId.eq(app_id as i64))
        .filter(adm_user_app_credential::Column::UserId.eq(user_id as i64))
}

/// 遗留清理基线查询只受登录用户限制；不能 join adm_app.enabled 或数据范围，
/// 否则应用停用、授权撤销后用户又会失去删除自己秘密的入口。
fn legacy_personal_credentials_for_user(
    user_id: i64,
) -> sea_orm::Select<adm_user_app_credential::Entity> {
    adm_user_app_credential::Entity::find()
        .filter(adm_user_app_credential::Column::UserId.eq(user_id))
}

async fn ensure_personal_allowed(app_id: i64, user_id: u64) -> Result<(), SvcError> {
    let scope = crate::svc::load_scope_ctx(user_id).await?;
    ensure_app_visible(&scope, app_id)?;
    let db = get_db_conn()?;
    let app = app_by_id(db.as_ref(), app_id).await?;
    if !app.enabled {
        return Err(bad_request("应用已停用"));
    }
    let auth = adm_app_auth::Entity::find()
        .filter(adm_app_auth::Column::AppId.eq(app_id))
        .one(db.as_ref())
        .await
        .map_err(db_error)?;
    if !auth.is_some_and(|row| row.personal_enabled) {
        return Err(bad_request("该应用未开放个人凭证"));
    }
    Ok(())
}

/// 审核口令失败的业务码与消息；由控制器还原为与原审核接口一致的 Ro。
#[derive(Debug)]
pub struct AuditPasswordRejected {
    pub code: String,
    pub message: String,
}

impl std::fmt::Display for AuditPasswordRejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AuditPasswordRejected {}

/// 已登录但缺少应用访问认证管理权限；控制器映射为 HTTP 403。
#[derive(Debug)]
pub struct AccessManagementForbidden;

impl std::fmt::Display for AccessManagementForbidden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("没有应用访问认证管理权限")
    }
}

impl std::error::Error for AccessManagementForbidden {}

pub struct AdmAppAccessSvc;

impl AdmAppAccessSvc {
    pub async fn status_by_code(
        app_code: &str,
        user_id: i64,
    ) -> Result<AdmAppAuthStatusVo, SvcError> {
        let db = get_db_conn()?;
        let app = adm_app::Entity::find()
            .filter(adm_app::Column::Code.eq(app_code))
            .one(db.as_ref())
            .await
            .map_err(db_error)?
            .ok_or_else(|| SvcError::NotFound(format!("应用 {app_code} 不存在")))?;
        let scope = crate::svc::load_scope_ctx(user_id as u64).await?;
        ensure_app_visible(&scope, app.id)?;
        Self::status_for_app(db.as_ref(), app, user_id, false).await
    }

    /// 列出本人全部已配置凭证，包括已停用、已撤销可见性或目录暂不可用的应用。
    /// 只返回删除所需的最小字段，不重新要求应用可见性，也不泄露共享策略。
    pub async fn legacy_personal_credentials(
        user_id: i64,
    ) -> Result<Vec<AdmLegacyPersonalCredentialVo>, SvcError> {
        let db = get_db_conn()?;
        let credentials = legacy_personal_credentials_for_user(user_id)
            .all(db.as_ref())
            .await
            .map_err(db_error)?;
        if credentials.is_empty() {
            return Ok(Vec::new());
        }
        let apps = adm_app::Entity::find()
            .filter(
                adm_app::Column::Id
                    .is_in(credentials.iter().map(|row| row.app_id).collect::<Vec<_>>()),
            )
            .all(db.as_ref())
            .await
            .map_err(db_error)?;
        let apps_by_id = apps
            .into_iter()
            .map(|app| (app.id, app))
            .collect::<std::collections::HashMap<_, _>>();
        let mut result = credentials
            .into_iter()
            .filter_map(|row| {
                let app = apps_by_id.get(&row.app_id)?;
                Some(AdmLegacyPersonalCredentialVo {
                    app_id: U64(app.id as u64),
                    app_code: app.code.clone(),
                    app_name: app.name.clone(),
                    personal_credential_id: U64(row.id as u64),
                    personal_credential_version: U64(row.credential_version as u64),
                    enabled: row.enabled,
                })
            })
            .collect::<Vec<_>>();
        result.sort_by(|a, b| a.app_code.cmp(&b.app_code));
        Ok(result)
    }

    pub async fn status_by_id(app_id: u64, user_id: i64) -> Result<AdmAppAuthStatusVo, SvcError> {
        require_management_urn("GET:/adm/app/{id}/access").await?;
        let db = get_db_conn()?;
        let app = app_by_id(db.as_ref(), app_id as i64).await?;
        Self::status_for_app(db.as_ref(), app, user_id, true).await
    }

    async fn status_for_app(
        db: &sea_orm::DatabaseConnection,
        app: adm_app::Model,
        user_id: i64,
        include_shared_details: bool,
    ) -> Result<AdmAppAuthStatusVo, SvcError> {
        let auth = adm_app_auth::Entity::find()
            .filter(adm_app_auth::Column::AppId.eq(app.id))
            .one(db)
            .await
            .map_err(db_error)?;
        let shared = adm_app_shared_credential::Entity::find()
            .filter(adm_app_shared_credential::Column::AppId.eq(app.id))
            .one(db)
            .await
            .map_err(db_error)?;
        let personal = adm_user_app_credential::Entity::find()
            .filter(adm_user_app_credential::Column::AppId.eq(app.id))
            .filter(adm_user_app_credential::Column::UserId.eq(user_id))
            .one(db)
            .await
            .map_err(db_error)?;
        let (adapter, open_mode, personal_enabled, shared_enabled, fallback, config, version) =
            match auth {
                Some(a) => (
                    a.adapter,
                    a.open_mode,
                    a.personal_enabled,
                    a.shared_enabled,
                    a.allow_shared_fallback,
                    a.config_json,
                    a.credential_version as u64,
                ),
                None => (
                    "none".to_string(),
                    "iframe".to_string(),
                    false,
                    false,
                    false,
                    None,
                    0,
                ),
            };
        Ok(AdmAppAuthStatusVo {
            app_id: U64(app.id as u64),
            app_code: app.code,
            adapter,
            open_mode,
            personal_enabled,
            shared_enabled,
            allow_shared_fallback: fallback,
            // 适配器参数与内部版本只对管理端展示；个人端只需知道能否使用。
            config_json: if include_shared_details { config } else { None },
            // 管理端需要区分“有记录但策略未启用”；普通用户只应看到当前真正可用的来源。
            shared_configured: shared.as_ref().is_some_and(|s| s.enabled)
                && (include_shared_details || shared_enabled),
            // 个人端只需要知道“有没有可用共享来源”，不回传共享账号和上游测试详情。
            shared_username: if include_shared_details {
                shared.as_ref().and_then(|s| s.username.clone())
            } else {
                None
            },
            shared_last_test_status: if include_shared_details {
                shared.as_ref().and_then(|s| s.last_test_status.clone())
            } else {
                None
            },
            shared_last_test_message: if include_shared_details {
                shared.as_ref().and_then(|s| s.last_test_message.clone())
            } else {
                None
            },
            shared_last_test_ms: if include_shared_details {
                shared
                    .as_ref()
                    .and_then(|s| s.last_test_ms.map(|v| U64(v as u64)))
            } else {
                None
            },
            // 关闭个人入口后仍需让本人看到并删除遗留秘密；用户名/测试详情则随入口关闭隐藏。
            personal_configured: personal.as_ref().is_some_and(|s| s.enabled),
            personal_username: if include_shared_details || personal_enabled {
                personal.as_ref().and_then(|s| s.username.clone())
            } else {
                None
            },
            personal_last_test_status: if include_shared_details || personal_enabled {
                personal.as_ref().and_then(|s| s.last_test_status.clone())
            } else {
                None
            },
            personal_last_test_message: if include_shared_details || personal_enabled {
                personal.as_ref().and_then(|s| s.last_test_message.clone())
            } else {
                None
            },
            personal_last_test_ms: if include_shared_details || personal_enabled {
                personal
                    .as_ref()
                    .and_then(|s| s.last_test_ms.map(|v| U64(v as u64)))
            } else {
                None
            },
            credential_version: U64(if include_shared_details { version } else { 0 }),
            shared_credential_id: U64(if include_shared_details {
                shared.as_ref().map(|row| row.id as u64).unwrap_or(0)
            } else {
                0
            }),
            shared_credential_version: U64(if include_shared_details {
                shared
                    .as_ref()
                    .map(|row| row.credential_version as u64)
                    .unwrap_or(0)
            } else {
                0
            }),
            personal_credential_id: U64(personal.as_ref().map(|row| row.id as u64).unwrap_or(0)),
            personal_credential_version: U64(personal
                .as_ref()
                .map(|row| row.credential_version as u64)
                .unwrap_or(0)),
        })
    }

    pub async fn save_config(
        app_id: u64,
        dto: AdmAppAuthConfigSaveDto,
        operator_id: u64,
    ) -> Result<(), SvcError> {
        require_management_urn("PUT:/adm/app/{id}/access/config").await?;
        validator::Validate::validate(&dto)?;
        validate_open_mode(&dto.open_mode)?;
        validate_config_json(&dto.config_json)?;
        if dto.adapter == "none" && (dto.personal_enabled || dto.shared_enabled) {
            return Err(bad_request("无认证适配器不能启用凭证来源"));
        }
        let db = get_db_conn()?;
        let app_id = app_id as i64;
        app_by_id(db.as_ref(), app_id).await?;
        // 这是请求进入时的快照；拿到行锁后必须复核，避免两个管理员基于同一
        // 页面快照互相覆盖。凭证写入也会推进 update_ms，因此并发凭证变更
        // 同样会让本次配置保存安全失败，而不是覆盖其版本递增。
        let snapshot = adm_app_auth::Entity::find()
            .filter(adm_app_auth::Column::AppId.eq(app_id))
            .one(db.as_ref())
            .await
            .map_err(db_error)?;
        let snapshot_token = snapshot
            .as_ref()
            .map(|row| (row.adapter.clone(), row.update_ms, row.credential_version));
        let request_now = now_ms() as i64;
        let now = std::cmp::max(
            request_now,
            snapshot
                .as_ref()
                .map(|row| row.update_ms.saturating_add(1))
                .unwrap_or(0),
        );
        // 锁与更新必须在同一事务：并发管理员不能在“读旧适配器”和 UPDATE
        // 之间把值改成 none，再由本请求凭过期旧值写回未实现适配器。
        let tx = db.begin().await.map_err(db_error)?;
        let locked = adm_app_auth::Entity::find()
            .filter(adm_app_auth::Column::AppId.eq(app_id))
            .lock_exclusive()
            .one(&tx)
            .await
            .map_err(db_error)?;
        let locked_token = locked
            .as_ref()
            .map(|row| (row.adapter.clone(), row.update_ms, row.credential_version));
        if snapshot_token != locked_token {
            tx.rollback().await.map_err(db_error)?;
            return Err(bad_request("认证配置或凭证已被其他操作修改，请刷新后重试"));
        }
        validate_adapter_change(
            &dto.adapter,
            locked.as_ref().map(|row| row.adapter.as_str()),
        )?;
        match locked {
            Some(row) => {
                let expected_update_ms = row.update_ms;
                let expected_adapter = row.adapter.clone();
                let expected_version = row.credential_version;
                let updated = adm_app_auth::Entity::update_many()
                    .filter(adm_app_auth::Column::AppId.eq(app_id))
                    .filter(adm_app_auth::Column::Adapter.eq(expected_adapter))
                    .filter(adm_app_auth::Column::UpdateMs.eq(expected_update_ms))
                    .filter(adm_app_auth::Column::CredentialVersion.eq(expected_version))
                    .col_expr(
                        adm_app_auth::Column::Adapter,
                        sea_orm::sea_query::Expr::value(dto.adapter),
                    )
                    .col_expr(
                        adm_app_auth::Column::OpenMode,
                        sea_orm::sea_query::Expr::value(dto.open_mode),
                    )
                    .col_expr(
                        adm_app_auth::Column::PersonalEnabled,
                        sea_orm::sea_query::Expr::value(dto.personal_enabled),
                    )
                    .col_expr(
                        adm_app_auth::Column::SharedEnabled,
                        sea_orm::sea_query::Expr::value(dto.shared_enabled),
                    )
                    .col_expr(
                        adm_app_auth::Column::AllowSharedFallback,
                        sea_orm::sea_query::Expr::value(dto.allow_shared_fallback),
                    )
                    .col_expr(
                        adm_app_auth::Column::ConfigJson,
                        sea_orm::sea_query::Expr::value(dto.config_json),
                    )
                    .col_expr(
                        adm_app_auth::Column::UpdaterId,
                        sea_orm::sea_query::Expr::value(operator_id as i64),
                    )
                    .col_expr(
                        adm_app_auth::Column::UpdateMs,
                        sea_orm::sea_query::Expr::value(now),
                    )
                    .exec(&tx)
                    .await
                    .map_err(db_error)?;
                if updated.rows_affected != 1 {
                    tx.rollback().await.map_err(db_error)?;
                    return Err(bad_request("认证配置已被其他管理员修改，请刷新后重试"));
                }
                Self::bump_policy_version(
                    &tx,
                    app_id,
                    operator_id as i64,
                    std::cmp::max(now.saturating_add(1), now_ms() as i64),
                )
                .await?;
            }
            None => {
                let row = adm_app_auth::ActiveModel {
                    id: Set(idworker::next_id().context("生成认证配置 ID 失败")? as i64),
                    app_id: Set(app_id),
                    adapter: Set(dto.adapter),
                    open_mode: Set(dto.open_mode),
                    personal_enabled: Set(dto.personal_enabled),
                    shared_enabled: Set(dto.shared_enabled),
                    allow_shared_fallback: Set(dto.allow_shared_fallback),
                    config_json: Set(dto.config_json),
                    credential_version: Set(0),
                    last_test_status: Set(None),
                    last_test_message: Set(None),
                    last_test_ms: Set(None),
                    creater_id: Set(operator_id as i64),
                    create_ms: Set(now),
                    updater_id: Set(operator_id as i64),
                    update_ms: Set(now),
                };
                row.insert(&tx).await.map_err(db_error)?;
            }
        }
        tx.commit().await.map_err(db_error)?;
        Ok(())
    }

    pub async fn save_shared(
        app_id: u64,
        dto: AdmSharedCredentialSaveDto,
        operator_id: u64,
    ) -> Result<(), SvcError> {
        Self::save_shared_with_urn(app_id, dto, operator_id, "PUT:/adm/app/{id}/access/shared")
            .await
    }

    /// 新前端专用路径。旧 adm 没有该路由，混部/回滚时会失败关闭，
    /// 不会把新页面的基线字段发给忽略它们的旧写入端点。
    pub async fn save_shared_v2(
        app_id: u64,
        dto: AdmSharedCredentialSaveDto,
        operator_id: u64,
    ) -> Result<(), SvcError> {
        Self::save_shared_with_urn(
            app_id,
            dto,
            operator_id,
            "PUT:/adm/app/{id}/access/shared-v2",
        )
        .await
    }

    async fn save_shared_with_urn(
        app_id: u64,
        dto: AdmSharedCredentialSaveDto,
        operator_id: u64,
        management_urn: &str,
    ) -> Result<(), SvcError> {
        require_management_urn(management_urn).await?;
        validator::Validate::validate(&dto)?;
        // 高危共享凭证操作必须由服务端重新验密；不能只信任前端先调用过
        // /adm/auth/verify-audit-password，否则直接 PUT 可绕过二次确认。
        let audit = crate::svc::AdmAuthSvc::verify_audit_password(
            operator_id,
            crate::dto::AdmVerifyAuditPasswordDto {
                audit_pswd: dto.audit_pswd.clone(),
            },
        )
        .await?;
        if audit.result != robotech::api::RoResult::Success {
            return Err(SvcError::Runtime(anyhow::Error::new(
                AuditPasswordRejected {
                    code: audit.code.unwrap_or_else(|| "ADM00007".to_string()),
                    message: audit.msg,
                },
            )));
        }
        let db = get_db_conn()?;
        let app_id = app_id as i64;
        app_by_id(db.as_ref(), app_id).await?;
        let request_baseline = shared_credential_row_snapshot(db.as_ref(), app_id).await?;
        let tx = db.begin().await.map_err(db_error)?;
        let auth_update_ms = lock_credential_parent(&tx, app_id).await?;
        let existing = adm_app_shared_credential::Entity::find()
            .filter(adm_app_shared_credential::Column::AppId.eq(app_id))
            .one(&tx)
            .await
            .map_err(db_error)?;
        let locked_baseline = credential_row_baseline(
            existing.as_ref().map(|row| row.id),
            existing.as_ref().map(|row| row.credential_version),
        );
        check_credential_write_baseline(
            dto.expected_credential_id,
            dto.expected_credential_version,
            request_baseline,
            locked_baseline,
        )?;
        let now = std::cmp::max(
            now_ms() as i64,
            existing
                .as_ref()
                .map(|row| row.update_ms.saturating_add(1))
                .unwrap_or(0),
        );
        let policy_now = next_policy_time(now, auth_update_ms);
        if dto.clear_secret {
            if let Some(row) = existing {
                let id = row.id;
                let expected_version = row.credential_version;
                let mut active: adm_app_shared_credential::ActiveModel = row.into();
                active.username = Set(None);
                // 覆盖密文与 nonce：清除后即使数据库被直接读取也无法再解密。
                active.secret_ciphertext = Set(String::new());
                active.secret_nonce = Set(String::new());
                active.enabled = Set(false);
                active.credential_version = Set(expected_version + 1);
                active.last_test_status = Set(None);
                active.last_test_message = Set(None);
                active.last_test_ms = Set(None);
                active.updater_id = Set(operator_id as i64);
                active.update_ms = Set(now);
                let result = adm_app_shared_credential::Entity::update_many()
                    .filter(adm_app_shared_credential::Column::Id.eq(id))
                    .filter(adm_app_shared_credential::Column::AppId.eq(app_id))
                    .filter(
                        adm_app_shared_credential::Column::CredentialVersion.eq(expected_version),
                    )
                    .set(active)
                    .exec(&tx)
                    .await
                    .map_err(db_error)?;
                if result.rows_affected != 1 {
                    tx.rollback().await.map_err(db_error)?;
                    return Err(credential_write_conflict());
                }
            }
            Self::bump_policy_version(&tx, app_id, operator_id as i64, policy_now).await?;
            tx.commit().await.map_err(db_error)?;
            return Ok(());
        }
        let secret = dto.secret.unwrap_or_default();
        let (ciphertext, nonce, key_version, new_version) = if secret.is_empty() {
            let row = existing
                .as_ref()
                .ok_or_else(|| bad_request("首次保存共享凭证必须输入密码或 token"))?;
            ensure_existing_secret_usable(
                row.enabled,
                &row.secret_ciphertext,
                &row.secret_nonce,
                "原共享凭证已清除，请重新输入密码或 token",
            )?;
            (
                row.secret_ciphertext.clone(),
                row.secret_nonce.clone(),
                row.key_version,
                row.credential_version + 1,
            )
        } else {
            let encrypted = cipher()?.encrypt(app_id, CredentialOwner::Shared, PURPOSE, &secret)?;
            let version = existing.as_ref().map_or(1, |r| r.credential_version + 1);
            (
                encrypted.ciphertext,
                encrypted.nonce,
                encrypted.key_version,
                version,
            )
        };
        match existing {
            Some(row) => {
                let id = row.id;
                let expected_version = row.credential_version;
                let mut active: adm_app_shared_credential::ActiveModel = row.into();
                active.username = Set(dto.username);
                active.secret_ciphertext = Set(ciphertext);
                active.secret_nonce = Set(nonce);
                active.key_version = Set(key_version);
                active.credential_version = Set(new_version);
                active.enabled = Set(true);
                active.last_test_status = Set(None);
                active.last_test_message = Set(None);
                active.last_test_ms = Set(None);
                active.updater_id = Set(operator_id as i64);
                active.update_ms = Set(now);
                let result = adm_app_shared_credential::Entity::update_many()
                    .filter(adm_app_shared_credential::Column::Id.eq(id))
                    .filter(adm_app_shared_credential::Column::AppId.eq(app_id))
                    .filter(
                        adm_app_shared_credential::Column::CredentialVersion.eq(expected_version),
                    )
                    .set(active)
                    .exec(&tx)
                    .await
                    .map_err(db_error)?;
                if result.rows_affected != 1 {
                    tx.rollback().await.map_err(db_error)?;
                    return Err(credential_write_conflict());
                }
            }
            None => {
                let row = adm_app_shared_credential::ActiveModel {
                    id: Set(idworker::next_id().context("生成共享凭证 ID 失败")? as i64),
                    app_id: Set(app_id),
                    username: Set(dto.username),
                    secret_ciphertext: Set(ciphertext),
                    secret_nonce: Set(nonce),
                    key_version: Set(key_version),
                    credential_version: Set(1),
                    enabled: Set(true),
                    last_test_status: Set(None),
                    last_test_message: Set(None),
                    last_test_ms: Set(None),
                    creater_id: Set(operator_id as i64),
                    create_ms: Set(now),
                    updater_id: Set(operator_id as i64),
                    update_ms: Set(now),
                };
                row.insert(&tx).await.map_err(db_error)?;
            }
        }
        Self::bump_policy_version(&tx, app_id, operator_id as i64, policy_now).await?;
        tx.commit().await.map_err(db_error)?;
        Ok(())
    }

    pub async fn save_personal(
        app_id: u64,
        user_id: u64,
        dto: AdmPersonalCredentialSaveDto,
    ) -> Result<(), SvcError> {
        validator::Validate::validate(&dto)?;
        ensure_personal_allowed(app_id as i64, user_id).await?;
        let db = get_db_conn()?;
        let app_id = app_id as i64;
        let user_id_i64 = user_id as i64;
        let request_baseline =
            personal_credential_row_snapshot(db.as_ref(), app_id, user_id_i64).await?;
        let tx = db.begin().await.map_err(db_error)?;
        let auth_update_ms = lock_credential_parent(&tx, app_id).await?;
        let existing = adm_user_app_credential::Entity::find()
            .filter(adm_user_app_credential::Column::AppId.eq(app_id))
            .filter(adm_user_app_credential::Column::UserId.eq(user_id_i64))
            .one(&tx)
            .await
            .map_err(db_error)?;
        let locked_baseline = credential_row_baseline(
            existing.as_ref().map(|row| row.id),
            existing.as_ref().map(|row| row.credential_version),
        );
        check_credential_write_baseline(
            dto.expected_credential_id,
            dto.expected_credential_version,
            request_baseline,
            locked_baseline,
        )?;
        let now = std::cmp::max(
            now_ms() as i64,
            existing
                .as_ref()
                .map(|row| row.update_ms.saturating_add(1))
                .unwrap_or(0),
        );
        let policy_now = next_policy_time(now, auth_update_ms);
        let secret = dto.secret.unwrap_or_default();
        let (ciphertext, nonce, key_version, new_version) = if secret.is_empty() {
            let row = existing
                .as_ref()
                .ok_or_else(|| bad_request("首次保存个人凭证必须输入密码或 token"))?;
            ensure_existing_secret_usable(
                row.enabled,
                &row.secret_ciphertext,
                &row.secret_nonce,
                "原个人凭证已清除，请重新输入密码或 token",
            )?;
            (
                row.secret_ciphertext.clone(),
                row.secret_nonce.clone(),
                row.key_version,
                row.credential_version + 1,
            )
        } else {
            let encrypted =
                cipher()?.encrypt(app_id, CredentialOwner::User(user_id_i64), PURPOSE, &secret)?;
            let version = existing.as_ref().map_or(1, |r| r.credential_version + 1);
            (
                encrypted.ciphertext,
                encrypted.nonce,
                encrypted.key_version,
                version,
            )
        };
        match existing {
            Some(row) => {
                let id = row.id;
                let expected_version = row.credential_version;
                let mut active: adm_user_app_credential::ActiveModel = row.into();
                active.username = Set(dto.username);
                active.secret_ciphertext = Set(ciphertext);
                active.secret_nonce = Set(nonce);
                active.key_version = Set(key_version);
                active.credential_version = Set(new_version);
                active.enabled = Set(true);
                active.last_test_status = Set(None);
                active.last_test_message = Set(None);
                active.last_test_ms = Set(None);
                active.updater_id = Set(user_id_i64);
                active.update_ms = Set(now);
                let result = adm_user_app_credential::Entity::update_many()
                    .filter(adm_user_app_credential::Column::Id.eq(id))
                    .filter(adm_user_app_credential::Column::AppId.eq(app_id))
                    .filter(adm_user_app_credential::Column::UserId.eq(user_id_i64))
                    .filter(adm_user_app_credential::Column::CredentialVersion.eq(expected_version))
                    .set(active)
                    .exec(&tx)
                    .await
                    .map_err(db_error)?;
                if result.rows_affected != 1 {
                    tx.rollback().await.map_err(db_error)?;
                    return Err(credential_write_conflict());
                }
            }
            None => {
                let row = adm_user_app_credential::ActiveModel {
                    id: Set(idworker::next_id().context("生成个人凭证 ID 失败")? as i64),
                    app_id: Set(app_id),
                    user_id: Set(user_id_i64),
                    username: Set(dto.username),
                    secret_ciphertext: Set(ciphertext),
                    secret_nonce: Set(nonce),
                    key_version: Set(key_version),
                    credential_version: Set(1),
                    enabled: Set(true),
                    last_test_status: Set(None),
                    last_test_message: Set(None),
                    last_test_ms: Set(None),
                    creater_id: Set(user_id_i64),
                    create_ms: Set(now),
                    updater_id: Set(user_id_i64),
                    update_ms: Set(now),
                };
                row.insert(&tx).await.map_err(db_error)?;
            }
        }
        // 不论新增、替换还是仅改用户名，都让网关尽快淘汰旧解析/会话缓存。
        Self::bump_policy_version(&tx, app_id, user_id_i64, policy_now).await?;
        tx.commit().await.map_err(db_error)?;
        Ok(())
    }

    pub async fn delete_personal(
        app_id: u64,
        user_id: u64,
        expected_credential_id: Option<U64>,
        expected_credential_version: Option<U64>,
    ) -> Result<(), SvcError> {
        // 删除是用户清理自己秘密的权利，不重新要求当前仍可见：应用停用、
        // personal_enabled 关闭或角色授权撤销后，也必须能删除遗留凭证。
        // user_id 来自登录上下文，且 SQL 同时限定 app_id，不能删除他人记录。
        let db = get_db_conn()?;
        let app_id_i64 = app_id as i64;
        let user_id_i64 = user_id as i64;
        let request_baseline =
            personal_credential_row_snapshot(db.as_ref(), app_id_i64, user_id_i64).await?;
        let tx = db.begin().await.map_err(db_error)?;
        let auth_update_ms = lock_credential_parent(&tx, app_id_i64).await?;
        let locked_row = adm_user_app_credential::Entity::find()
            .filter(adm_user_app_credential::Column::AppId.eq(app_id_i64))
            .filter(adm_user_app_credential::Column::UserId.eq(user_id_i64))
            .one(&tx)
            .await
            .map_err(db_error)?;
        let locked_baseline = credential_row_baseline(
            locked_row.as_ref().map(|row| row.id),
            locked_row.as_ref().map(|row| row.credential_version),
        );
        check_credential_write_baseline(
            expected_credential_id,
            expected_credential_version,
            request_baseline,
            locked_baseline,
        )?;
        delete_personal_for_user(app_id, user_id)
            .exec(&tx)
            .await
            .map_err(db_error)?;
        let policy_now = next_policy_time(auth_update_ms, auth_update_ms);
        Self::bump_policy_version(&tx, app_id_i64, user_id as i64, policy_now).await?;
        tx.commit().await.map_err(db_error)?;
        Ok(())
    }

    /// gatex 内部解析：调用方必须先完成服务间认证。
    /// 这里再次校验用户、应用可见性与启用状态，防止绕过桌面直接请求路由。
    /// uiam 发布校验：只回答应用是否存在/启用以及认证策略，不校验用户可见性，
    /// 因为发布是管理员动作；真正的凭证解析仍会按最终用户重新计算可见范围。
    pub async fn validate_bindings(app_codes: &[String]) -> Result<Vec<AdmAppBindingVo>, SvcError> {
        let codes: Vec<String> = app_codes
            .iter()
            .map(|code| code.trim().to_string())
            .filter(|code| !code.is_empty())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        if codes.len() > 200 {
            return Err(bad_request("一次最多校验 200 个应用编码"));
        }
        if codes.is_empty() {
            return Ok(Vec::new());
        }
        let db = get_db_conn()?;
        let apps = adm_app::Entity::find()
            .filter(adm_app::Column::Code.is_in(codes.clone()))
            .all(db.as_ref())
            .await
            .map_err(db_error)?;
        let auths = adm_app_auth::Entity::find()
            .filter(adm_app_auth::Column::AppId.is_in(apps.iter().map(|app| app.id)))
            .all(db.as_ref())
            .await
            .map_err(db_error)?;
        let mut auth_by_app: std::collections::HashMap<i64, adm_app_auth::Model> =
            auths.into_iter().map(|row| (row.app_id, row)).collect();
        Ok(codes
            .into_iter()
            .map(|code| {
                let app = apps.iter().find(|app| app.code == code);
                let auth = app.and_then(|app| auth_by_app.remove(&app.id));
                AdmAppBindingVo {
                    app_code: code,
                    exists: app.is_some(),
                    enabled: app.is_some_and(|app| app.enabled),
                    adapter: auth.as_ref().map(|row| row.adapter.clone()),
                    open_mode: auth.map(|row| row.open_mode),
                }
            })
            .collect())
    }

    pub async fn resolve_for_gateway(
        app_code: &str,
        user_id: u64,
        prefer_shared: bool,
    ) -> Result<AdmResolvedCredentialVo, SvcError> {
        // 内部接口只服务真实桌面用户；0 是系统/未登录占位，不能用于可见性计算。
        if user_id == 0 {
            return Err(SvcError::Runtime(anyhow::anyhow!(
                "内部解析缺少真实用户 ID"
            )));
        }
        let db = get_db_conn()?;
        let conn = db.as_ref();
        let app = adm_app::Entity::find()
            .filter(adm_app::Column::Code.eq(app_code))
            .filter(adm_app::Column::Enabled.eq(true))
            .one(conn)
            .await
            .map_err(db_error)?
            .ok_or_else(|| SvcError::NotFound(format!("应用 {app_code} 不存在或已停用")))?;
        let scope = crate::svc::load_scope_ctx(user_id).await?;
        ensure_app_visible(&scope, app.id)?;
        let auth = adm_app_auth::Entity::find()
            .filter(adm_app_auth::Column::AppId.eq(app.id))
            .one(conn)
            .await
            .map_err(db_error)?
            .ok_or_else(|| SvcError::NotFound("应用未配置访问认证".to_string()))?;
        if auth.adapter == "none" {
            // none 也返回最小策略，让网关知道「不注入头、不清除客户端登录态」。
            return Ok(AdmResolvedCredentialVo {
                app_code: app.code,
                adapter: auth.adapter,
                open_mode: auth.open_mode,
                owner: "none".to_string(),
                username: None,
                secret: String::new(),
                config_json: auth.config_json,
                allow_shared_fallback: false,
                credential_version: auth.credential_version as u64, // 内部 VO 保持 u64，不经过 JS。
            });
        }

        if prefer_shared && !auth.allow_shared_fallback {
            return Err(bad_request("应用策略不允许个人凭证回退共享"));
        }
        if prefer_shared && !auth.shared_enabled {
            return Err(bad_request("应用未启用共享凭证，无法切换到共享身份"));
        }
        let personal = if auth.personal_enabled && !prefer_shared {
            adm_user_app_credential::Entity::find()
                .filter(adm_user_app_credential::Column::AppId.eq(app.id))
                .filter(adm_user_app_credential::Column::UserId.eq(user_id as i64))
                .filter(adm_user_app_credential::Column::Enabled.eq(true))
                .one(conn)
                .await
                .map_err(db_error)?
        } else {
            None
        };
        let shared = if auth.shared_enabled {
            adm_app_shared_credential::Entity::find()
                .filter(adm_app_shared_credential::Column::AppId.eq(app.id))
                .filter(adm_app_shared_credential::Column::Enabled.eq(true))
                .one(conn)
                .await
                .map_err(db_error)?
        } else {
            None
        };

        // 有个人凭证时优先；是否允许它在上游失效后回退共享由网关按配置决定。
        // 本方法只返回当前选中的一份，绝不把两份秘密一起交给调用方。
        let (owner, username, ciphertext, nonce, key_version, version) = if let Some(row) = personal
        {
            (
                "personal",
                row.username,
                row.secret_ciphertext,
                row.secret_nonce,
                row.key_version,
                row.credential_version,
            )
        } else if let Some(row) = shared {
            (
                "shared",
                row.username,
                row.secret_ciphertext,
                row.secret_nonce,
                row.key_version,
                row.credential_version,
            )
        } else {
            return Err(SvcError::NotFound("没有可用的应用凭证".to_string()));
        };
        let owner_key = if owner == "personal" {
            CredentialOwner::User(user_id as i64)
        } else {
            CredentialOwner::Shared
        };
        let encrypted = crate::utils::EncryptedSecret {
            ciphertext,
            nonce,
            key_version,
        };
        let secret = cipher()?.decrypt(app.id, owner_key, PURPOSE, &encrypted)?;
        Ok(AdmResolvedCredentialVo {
            app_code: app.code,
            adapter: auth.adapter,
            open_mode: auth.open_mode,
            owner: owner.to_string(),
            username,
            secret,
            config_json: auth.config_json,
            allow_shared_fallback: auth.allow_shared_fallback,
            // 策略版本覆盖个人保存/删除与共享变更；兼容尚未递增策略版本的旧数据，
            // 至少使用当前选中凭证自身的版本。
            credential_version: std::cmp::max(auth.credential_version, version) as u64,
        })
    }

    async fn bump_policy_version(
        db: &impl sea_orm::ConnectionTrait,
        app_id: i64,
        operator_id: i64,
        now: i64,
    ) -> Result<(), SvcError> {
        // 原子自增：不同用户并发保存个人凭证时也不能丢失版本递增，
        // 否则旧的网关解析/会话缓存可能在 secret 已更换后继续命中。
        let result = adm_app_auth::Entity::update_many()
            .col_expr(
                adm_app_auth::Column::CredentialVersion,
                sea_orm::sea_query::Expr::col(adm_app_auth::Column::CredentialVersion).add(1),
            )
            .col_expr(
                adm_app_auth::Column::UpdaterId,
                sea_orm::sea_query::Expr::value(operator_id),
            )
            .col_expr(
                adm_app_auth::Column::UpdateMs,
                sea_orm::sea_query::Expr::value(now),
            )
            .filter(adm_app_auth::Column::AppId.eq(app_id))
            .exec(db)
            .await
            .map_err(db_error)?;
        // 调用方均在事务中；返回错误后 SeaORM Drop 会回滚，不允许出现
        // 凭证已写入但策略版本未推进、网关继续命中旧缓存的半提交状态。
        if result.rows_affected != 1 {
            return Err(credential_write_conflict());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_empty_scope_denies_but_unrestricted_allows() {
        assert!(app_is_visible(None, 7));
        assert!(!app_is_visible(Some(&[]), 7));
        assert!(!app_is_visible(Some(&[-1]), 7));
        assert!(app_is_visible(Some(&[3, 7]), 7));
    }

    #[test]
    fn config_rejects_secret_like_keys_and_non_object_json() {
        assert!(validate_config_json(&None).is_ok());
        assert!(validate_config_json(&Some(r#"{"headerName":"X-Token"}"#.into())).is_ok());
        assert!(validate_config_json(&Some("[]".into())).is_err());
        assert!(validate_config_json(&Some(r#"{"token":"abc"}"#.into())).is_err());
        assert!(validate_config_json(&Some(r#"{"headerName":"X-User-Id"}"#.into())).is_err());
        assert!(validate_config_json(&Some(r#"{"headerName":"x-session-id"}"#.into())).is_err());
        assert!(validate_config_json(&Some(r#"{"headerName":"X-Token"}"#.into())).is_ok());
        assert!(validate_config_json(&Some("not-json".into())).is_err());
    }

    #[test]
    fn credential_write_dto_debug_never_contains_secrets() {
        let shared = AdmSharedCredentialSaveDto {
            username: Some("alice".into()),
            secret: Some("plain-secret".into()),
            expected_credential_id: None,
            expected_credential_version: None,
            clear_secret: false,
            audit_pswd: "a".repeat(64),
        };
        let debug = format!("{shared:?}");
        assert!(!debug.contains("plain-secret"));
        assert!(!debug.contains(&"a".repeat(64)));
        assert!(debug.contains("***"));

        let personal = AdmPersonalCredentialSaveDto {
            username: None,
            secret: Some("personal-secret".into()),
            expected_credential_id: None,
            expected_credential_version: None,
        };
        assert!(!format!("{personal:?}").contains("personal-secret"));
    }

    #[test]
    fn credential_write_baseline_rejects_stale_id_version_and_request_snapshot() {
        let current = (42, 3);
        assert!(credential_write_baseline_matches(
            Some(U64(42)),
            Some(U64(3)),
            current,
            current,
        ));
        // 缺少 expected 的旧客户端不能绕过基线校验。
        assert!(!credential_write_baseline_matches(
            None, None, current, current
        ));
        assert!(!credential_write_baseline_matches(
            Some(U64(42)),
            None,
            current,
            current,
        ));
        assert!(!credential_write_baseline_matches(
            Some(U64(42)),
            Some(U64(2)),
            (42, 2),
            current,
        ));
        assert!(!credential_write_baseline_matches(
            Some(U64(41)),
            Some(U64(3)),
            (41, 3),
            current,
        ));
        assert!(!credential_write_baseline_matches(
            None,
            None,
            (42, 2),
            current
        ));
        // 删除后重建会换 ID，即使新版本从 1 开始也不能接受旧页面。
        assert!(!credential_write_baseline_matches(
            Some(U64(42)),
            Some(U64(1)),
            (42, 1),
            (99, 1),
        ));
        // 首次插入前基线为 (0,0)；等待期间他人已插入时必须冲突。
        assert!(!credential_write_baseline_matches(
            Some(U64(0)),
            Some(U64(0)),
            (0, 0),
            (99, 1),
        ));
    }

    #[test]
    fn expected_credential_version_accepts_frontend_string_and_json_number() {
        let from_string: AdmPersonalCredentialSaveDto = serde_json::from_str(
            r#"{"expectedCredentialId":"42","expectedCredentialVersion":"7"}"#,
        )
        .expect("字符串 U64 应可反序列化");
        assert_eq!(from_string.expected_credential_id.map(|v| v.0), Some(42));
        assert_eq!(
            from_string.expected_credential_version.map(|v| v.0),
            Some(7)
        );

        let from_number: AdmPersonalCredentialSaveDto =
            serde_json::from_str(r#"{"expectedCredentialId":42,"expectedCredentialVersion":7}"#)
                .expect("JSON 数字 U64 应可反序列化");
        assert_eq!(from_number.expected_credential_id.map(|v| v.0), Some(42));
        assert_eq!(
            from_number.expected_credential_version.map(|v| v.0),
            Some(7)
        );
    }

    #[test]
    fn resolved_internal_vo_debug_has_only_configured_flag() {
        let value = AdmResolvedCredentialVo {
            app_code: "consul".into(),
            adapter: "consul-token".into(),
            open_mode: "iframe".into(),
            owner: "personal".into(),
            username: Some("alice".into()),
            secret: "unique-upstream-secret".into(),
            config_json: None,
            allow_shared_fallback: true,
            credential_version: 9,
        };
        let debug = format!("{value:?}");
        assert!(!debug.contains("unique-upstream-secret"));
        assert!(debug.contains("secret_configured: true"));
    }

    #[test]
    fn blank_secret_cannot_reenable_a_cleared_or_disabled_record() {
        assert!(ensure_existing_secret_usable(true, "cipher", "nonce", "cleared").is_ok());
        for (enabled, ciphertext, nonce) in [
            (false, "cipher", "nonce"),
            (true, "", "nonce"),
            (true, "cipher", ""),
        ] {
            let error = ensure_existing_secret_usable(enabled, ciphertext, nonce, "cleared")
                .expect_err("空秘密记录必须拒绝留空保留");
            assert!(matches!(error, SvcError::Validation(_)));
        }
    }

    #[test]
    fn personal_delete_is_scoped_only_to_self_and_app() {
        use sea_orm::{DatabaseBackend, QueryTrait};
        let sql = delete_personal_for_user(42, 2)
            .build(DatabaseBackend::Postgres)
            .to_string();
        let normalized = sql.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(normalized.starts_with("DELETE FROM \"adm_user_app_credential\""));
        assert!(normalized.contains("\"app_id\" = 42"), "{normalized}");
        assert!(normalized.contains("\"user_id\" = 2"), "{normalized}");
        assert!(!normalized.to_ascii_lowercase().contains("adm_role"));
        assert!(!normalized.to_ascii_lowercase().contains("adm_app_scope"));
    }

    #[test]
    fn legacy_baseline_query_is_scoped_only_to_current_user() {
        use sea_orm::{DatabaseBackend, QueryTrait};
        let sql = legacy_personal_credentials_for_user(2)
            .build(DatabaseBackend::Postgres)
            .to_string();
        let normalized = sql.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(normalized.starts_with("SELECT"), "{normalized}");
        let predicate = normalized.split(" WHERE ").nth(1).unwrap_or("");
        assert!(predicate.contains("\"user_id\" = 2"), "{normalized}");
        assert!(!predicate.contains("\"app_id\""), "{normalized}");
        assert!(!normalized.contains("JOIN"), "{normalized}");
        assert!(!normalized.to_ascii_lowercase().contains("adm_app."));
        assert!(!predicate.contains("enabled"), "{normalized}");
        assert!(!normalized.to_ascii_lowercase().contains("adm_role"));
    }

    #[test]
    fn adapter_and_open_mode_use_contract_values() {
        assert!(validate_adapter_change("consul-token", None).is_ok());
        assert!(validate_adapter_change("dbx-session", None).is_ok());
        assert!(validate_adapter_change("unknown", None).is_err());
        for blocked in RUNTIME_UNSUPPORTED_ADAPTERS {
            assert!(
                validate_adapter_change(blocked, None).is_err(),
                "{blocked} 不允许新增或切入"
            );
            assert!(
                validate_adapter_change(blocked, Some(blocked)).is_ok(),
                "{blocked} 旧行必须允许原样保存其他配置"
            );
            assert!(
                validate_adapter_change(blocked, Some("none")).is_err(),
                "{blocked} 不允许从其他适配器切入"
            );
        }
        assert!(validate_open_mode("external").is_ok());
        assert!(validate_open_mode("popup").is_err());
    }
}
