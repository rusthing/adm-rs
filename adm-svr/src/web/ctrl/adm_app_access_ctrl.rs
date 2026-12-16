//! 应用访问认证管理与个人凭证控制器。
//!
//! 管理端路径以 `/adm/app/{id}/access` 为根；个人端固定使用当前登录用户，
//! 不接受请求体或路径中的他人 user_id。所有响应均为状态 VO，不含秘密。

use crate::dto::{
    AdmAppAuthConfigSaveDto, AdmAppBindingValidateDto, AdmCredentialResolveDto,
    AdmPersonalCredentialSaveDto, AdmSharedCredentialSaveDto,
};
use crate::svc::AdmAppAccessSvc;
use crate::vo::{AdmAppAuthStatusVo, AdmAppBindingVo, AdmMyAppAccessData, AdmResolvedCredentialVo};
use axum::Json;
use axum::debug_handler;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use robotech::api::{Ro, U64};
use robotech::svc::SvcError;
use robotech::web::CtrlError;
use serde::Deserialize;

fn operator(headers: &HeaderMap) -> Result<u64, CtrlError> {
    crate::web::auth::current_user_id(headers)
        .map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))
}

fn ok<T>(message: &str, data: T) -> Json<Ro<T>> {
    Json(Ro::success(message.to_string()).extra(Some(data)))
}

pub enum AppAccessError {
    Forbidden,
    Ctrl(CtrlError),
}

impl From<CtrlError> for AppAccessError {
    fn from(value: CtrlError) -> Self {
        Self::Ctrl(value)
    }
}

impl IntoResponse for AppAccessError {
    fn into_response(self) -> Response {
        match self {
            Self::Forbidden => (
                StatusCode::FORBIDDEN,
                Json(
                    Ro::<()>::warn("没有应用访问认证管理权限".to_string())
                        .code(Some(crate::cst::ADM_CODE_FORBIDDEN.to_string())),
                ),
            )
                .into_response(),
            Self::Ctrl(error) => error.into_response(),
        }
    }
}

/// 凭证边界不把 anyhow/数据库/解密异常原文返回浏览器或内部调用方。
/// 可预期的参数校验、未找到和业务拒绝保留原文，便于用户修正配置。
fn credential_ctrl_error(error: robotech::svc::SvcError) -> CtrlError {
    use robotech::svc::SvcError;
    match error {
        SvcError::Validation(_) | SvcError::Validations(_) | SvcError::NotFound(_) => {
            CtrlError::Svc(error)
        }
        SvcError::Runtime(_) => {
            // 不记录底层错误全文：数据库/加密依赖的错误格式不受本模块控制，
            // 固定结果码可避免未来意外把敏感上下文带入日志。
            tracing::warn!(target: "adm::app_access", result = "runtime_error", "凭证服务内部错误");
            CtrlError::Svc(SvcError::Runtime(anyhow::anyhow!(
                "凭证服务暂不可用，请联系管理员检查密钥、数据库与内部认证配置"
            )))
        }
        _other => {
            tracing::warn!(target: "adm::app_access", result = "unexpected_error", "凭证服务未预期错误");
            CtrlError::Svc(SvcError::Runtime(anyhow::anyhow!(
                "凭证服务暂不可用，请稍后重试或联系管理员"
            )))
        }
    }
}

fn credential_error(error: robotech::svc::SvcError) -> AppAccessError {
    use robotech::svc::SvcError;
    if let SvcError::Runtime(detail) = &error
        && detail
            .downcast_ref::<crate::svc::AccessManagementForbidden>()
            .is_some()
    {
        AppAccessError::Forbidden
    } else {
        AppAccessError::Ctrl(credential_ctrl_error(error))
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppCodeQuery {
    pub app_code: Option<String>,
    /// `legacy=1`/`true` 时返回本人全部遗留凭证的最小清理基线。
    pub legacy: Option<String>,
}

impl AppCodeQuery {
    fn wants_legacy(&self) -> bool {
        self.legacy
            .as_deref()
            .is_some_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "1" | "true"))
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonalDeleteQuery {
    /// 凭证行 ID 乐观锁；缺失时按过期页面冲突处理。
    pub expected_credential_id: Option<U64>,
    /// 凭证行版本乐观锁，不是全局策略版本；缺失时按过期页面冲突处理。
    pub expected_credential_version: Option<U64>,
}

#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn resolve_internal(
    Json(dto): Json<AdmCredentialResolveDto>,
) -> Result<Json<Ro<AdmResolvedCredentialVo>>, CtrlError> {
    let data = AdmAppAccessSvc::resolve_for_gateway(&dto.app_code, dto.user_id, dto.prefer_shared)
        .await
        .map_err(credential_ctrl_error)?;
    Ok(ok("解析成功", data))
}

/// uiam 发布前校验；仅由服务间 HMAC 路由暴露，不进入公开 OpenAPI。
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn validate_bindings_internal(
    Json(dto): Json<AdmAppBindingValidateDto>,
) -> Result<Json<Ro<Vec<AdmAppBindingVo>>>, CtrlError> {
    Ok(ok(
        "校验完成",
        AdmAppAccessSvc::validate_bindings(&dto.app_codes)
            .await
            .map_err(credential_ctrl_error)?,
    ))
}

#[utoipa::path(get, path = "/adm/app/{id}/access", params(("id" = u64, Path)), responses((status = OK, body = Ro<AdmAppAuthStatusVo>)))]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn admin_status(
    headers: HeaderMap,
    Path(app_id): Path<u64>,
) -> Result<Json<Ro<AdmAppAuthStatusVo>>, AppAccessError> {
    let user_id = operator(&headers)? as i64;
    Ok(ok(
        "查询成功",
        AdmAppAccessSvc::status_by_id(app_id, user_id)
            .await
            .map_err(credential_error)?,
    ))
}

#[utoipa::path(put, path = "/adm/app/{id}/access/config", params(("id" = u64, Path)), request_body = AdmAppAuthConfigSaveDto, responses((status = OK)))]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn save_config(
    headers: HeaderMap,
    Path(app_id): Path<u64>,
    Json(dto): Json<AdmAppAuthConfigSaveDto>,
) -> Result<Json<Ro<()>>, AppAccessError> {
    let operator_id = operator(&headers)?;
    AdmAppAccessSvc::save_config(app_id, dto, operator_id)
        .await
        .map_err(credential_error)?;
    Ok(ok("保存成功", ()))
}

#[utoipa::path(put, path = "/adm/app/{id}/access/shared", params(("id" = u64, Path)), request_body = AdmSharedCredentialSaveDto, responses((status = OK)))]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn save_shared(
    headers: HeaderMap,
    Path(app_id): Path<u64>,
    Json(dto): Json<AdmSharedCredentialSaveDto>,
) -> Result<Json<Ro<()>>, AppAccessError> {
    let operator_id = operator(&headers)?;
    if let Err(error) = AdmAppAccessSvc::save_shared(app_id, dto, operator_id).await {
        if let robotech::svc::SvcError::Runtime(detail) = &error
            && let Some(rejected) = detail.downcast_ref::<crate::svc::AuditPasswordRejected>()
        {
            return Ok(Json(
                Ro::warn(rejected.message.clone()).code(Some(rejected.code.clone())),
            ));
        }
        return Err(credential_error(error));
    }
    Ok(ok("共享凭证已保存", ()))
}

#[utoipa::path(put, path = "/adm/app/{id}/access/shared-v2", params(("id" = u64, Path)), request_body = AdmSharedCredentialSaveDto, responses((status = OK)))]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn save_shared_v2(
    headers: HeaderMap,
    Path(app_id): Path<u64>,
    Json(dto): Json<AdmSharedCredentialSaveDto>,
) -> Result<Json<Ro<()>>, AppAccessError> {
    let operator_id = operator(&headers)?;
    if let Err(error) = AdmAppAccessSvc::save_shared_v2(app_id, dto, operator_id).await {
        if let robotech::svc::SvcError::Runtime(detail) = &error
            && let Some(rejected) = detail.downcast_ref::<crate::svc::AuditPasswordRejected>()
        {
            return Ok(Json(
                Ro::warn(rejected.message.clone()).code(Some(rejected.code.clone())),
            ));
        }
        return Err(credential_error(error));
    }
    Ok(ok("共享凭证已保存", ()))
}

#[utoipa::path(
    get,
    path = "/adm/my/app-access",
    params(
        ("appCode" = Option<String>, Query, description = "应用编码；普通状态查询必填"),
        ("legacy" = Option<String>, Query, description = "legacy=1 或 true 时忽略 appCode，返回本人全部遗留凭证的最小清理基线")
    ),
    responses((status = OK, body = Ro<AdmMyAppAccessData>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn my_status(
    headers: HeaderMap,
    Query(query): Query<AppCodeQuery>,
) -> Result<Response, AppAccessError> {
    let user_id = operator(&headers)?;
    if query.wants_legacy() {
        let rows = AdmAppAccessSvc::legacy_personal_credentials(user_id as i64)
            .await
            .map_err(credential_error)?;
        return Ok(ok("查询成功", AdmMyAppAccessData::Legacy(rows)).into_response());
    }
    let app_code = query.app_code.as_deref().unwrap_or("").trim();
    if app_code.is_empty() {
        return Err(AppAccessError::Ctrl(CtrlError::Svc(SvcError::Validation(
            validator::ValidationError::new("app_code_required")
                .with_message("缺少 appCode".into()),
        ))));
    }
    let status = AdmAppAccessSvc::status_by_code(app_code, user_id as i64)
        .await
        .map_err(credential_error)?;
    Ok(ok("查询成功", AdmMyAppAccessData::Status(status)).into_response())
}

#[utoipa::path(put, path = "/adm/my/app-access/{app_id}", params(("app_id" = u64, Path)), request_body = AdmPersonalCredentialSaveDto, responses((status = OK)))]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn save_my(
    headers: HeaderMap,
    Path(app_id): Path<u64>,
    Json(dto): Json<AdmPersonalCredentialSaveDto>,
) -> Result<Json<Ro<()>>, AppAccessError> {
    let user_id = operator(&headers)?;
    AdmAppAccessSvc::save_personal(app_id, user_id, dto)
        .await
        .map_err(credential_error)?;
    Ok(ok("个人凭证已保存", ()))
}

#[utoipa::path(put, path = "/adm/my/app-access/{app_id}/credential", params(("app_id" = u64, Path)), request_body = AdmPersonalCredentialSaveDto, responses((status = OK)))]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn save_my_v2(
    headers: HeaderMap,
    Path(app_id): Path<u64>,
    Json(dto): Json<AdmPersonalCredentialSaveDto>,
) -> Result<Json<Ro<()>>, AppAccessError> {
    let user_id = operator(&headers)?;
    AdmAppAccessSvc::save_personal(app_id, user_id, dto)
        .await
        .map_err(credential_error)?;
    Ok(ok("个人凭证已保存", ()))
}

#[utoipa::path(delete, path = "/adm/my/app-access/{app_id}", params(("app_id" = u64, Path), ("expectedCredentialId" = Option<String>, Query), ("expectedCredentialVersion" = Option<String>, Query)), responses((status = OK)))]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn delete_my(
    headers: HeaderMap,
    Path(app_id): Path<u64>,
    Query(query): Query<PersonalDeleteQuery>,
) -> Result<Json<Ro<()>>, AppAccessError> {
    let user_id = operator(&headers)?;
    AdmAppAccessSvc::delete_personal(
        app_id,
        user_id,
        query.expected_credential_id,
        query.expected_credential_version,
    )
    .await
    .map_err(credential_error)?;
    Ok(ok("个人凭证已删除", ()))
}

#[utoipa::path(delete, path = "/adm/my/app-access/{app_id}/credential", params(("app_id" = u64, Path), ("expectedCredentialId" = Option<String>, Query), ("expectedCredentialVersion" = Option<String>, Query)), responses((status = OK)))]
/// 新版本化删除路径，语义与 `delete_my` 相同；旧 adm 不注册此路径。
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn delete_my_v2(
    headers: HeaderMap,
    Path(app_id): Path<u64>,
    Query(query): Query<PersonalDeleteQuery>,
) -> Result<Json<Ro<()>>, AppAccessError> {
    let user_id = operator(&headers)?;
    AdmAppAccessSvc::delete_personal(
        app_id,
        user_id,
        query.expected_credential_id,
        query.expected_credential_version,
    )
    .await
    .map_err(credential_error)?;
    Ok(ok("个人凭证已删除", ()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn my_status_query_distinguishes_legacy_cleanup_from_app_status() {
        let legacy: AppCodeQuery = serde_json::from_str(r#"{"legacy":"1"}"#).unwrap();
        assert!(legacy.wants_legacy());
        let legacy_true: AppCodeQuery = serde_json::from_str(r#"{"legacy":"true"}"#).unwrap();
        assert!(legacy_true.wants_legacy());
        let status: AppCodeQuery = serde_json::from_str(r#"{"appCode":"dbx"}"#).unwrap();
        assert!(!status.wants_legacy());
        assert_eq!(status.app_code.as_deref(), Some("dbx"));
        let legacy_false: AppCodeQuery =
            serde_json::from_str(r#"{"appCode":"dbx","legacy":"0"}"#).unwrap();
        assert!(!legacy_false.wants_legacy());
    }

    #[test]
    fn my_app_access_untagged_data_keeps_runtime_json_shape() {
        let legacy = AdmMyAppAccessData::Legacy(vec![]);
        assert_eq!(serde_json::to_value(legacy).unwrap(), serde_json::json!([]));

        let status = AdmAppAuthStatusVo {
            app_id: U64(21),
            app_code: "dbx".to_string(),
            adapter: "dbx-session".to_string(),
            open_mode: "iframe".to_string(),
            personal_enabled: true,
            shared_enabled: true,
            allow_shared_fallback: false,
            config_json: Some(r#"{"basePath":"/dbx"}"#.to_string()),
            shared_configured: true,
            shared_username: None,
            shared_last_test_status: None,
            shared_last_test_message: None,
            shared_last_test_ms: None,
            personal_configured: false,
            personal_username: None,
            personal_last_test_status: None,
            personal_last_test_message: None,
            personal_last_test_ms: None,
            credential_version: U64(8),
            shared_credential_id: U64(0),
            shared_credential_version: U64(0),
            personal_credential_id: U64(0),
            personal_credential_version: U64(0),
        };
        let encoded = serde_json::to_value(AdmMyAppAccessData::Status(status)).unwrap();
        assert_eq!(encoded["appCode"], "dbx");
        assert_eq!(encoded["appId"], "21");
        assert!(encoded.get("personalCredentialId").is_some());
        assert!(encoded.get("oneOf").is_none());
    }

    #[tokio::test]
    async fn management_forbidden_maps_to_403_and_project_code() {
        let error = robotech::svc::SvcError::Runtime(anyhow::Error::new(
            crate::svc::AccessManagementForbidden,
        ));
        let response = credential_error(error).into_response();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["code"], crate::cst::ADM_CODE_FORBIDDEN);
        assert!(!String::from_utf8_lossy(&bytes).contains("Runtime"));
    }
}
