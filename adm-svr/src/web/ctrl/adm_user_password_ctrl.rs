//! # 用户口令管理控制器
//!
//! 三类接口：
//! * `POST /adm/user/{id}/reset-password` —— 按当前规则重置登录口令；
//! * `POST /adm/user/{id}/init-password` —— 新建用户留空口令后补生成；
//! * `GET|PUT /adm/user/init-password-rule` —— 查看/修改生成规则。
//!
//! 生成的明文只随响应回一次，服务端只留摘要。身份、数据范围、接口级授权都在
//! 路由上的 `require_auth` 中间件里做完；处理器只从 `X-User-Id` 取操作者 ID 写审计列。

use crate::dto::AdmInitPasswordRuleDto;
use crate::svc::AdmUserSvc;
use crate::vo::{AdmInitPasswordRuleVo, AdmInitPasswordVo};
use crate::web::auth::current_user_id;
use axum::debug_handler;
use axum::extract::Path;
use axum::http::HeaderMap;
use axum::response::Json;
use robotech::api::Ro;
use robotech::web::CtrlError;

/// # 重置用户登录口令
///
/// ## 路径参数
/// * `id` - 目标用户 ID
///
/// ## 请求头
/// * `X-User-Id` - 由 `require_auth` 中间件校验后注入；缺失返回 HTTP 401 + `ADM00005`
///
/// ## 返回值
/// * `Ro<AdmInitPasswordVo>` - 重置成功，`extra` 里是本次生成的明文（仅此一次）
/// * HTTP 401 + `ADM00005` - 未登录（中间件返回）
/// * HTTP 403 + `ADM00011` - 无权限点（`authz = "enforce"` 时）
#[utoipa::path(
    post,
    path = "/adm/user/{id}/reset-password",
    params(
        ("id" = u64, Path, description = "用户 ID")
    ),
    responses((status = OK, description = "口令重置成功"))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn reset_password(
    headers: HeaderMap,
    Path(id): Path<u64>,
) -> Result<Json<Ro<AdmInitPasswordVo>>, CtrlError> {
    // 身份、数据范围、接口级授权都由路由上的 require_auth 中间件保证，
    // 这里只取操作者 ID 写审计列。
    let operator_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    Ok(Json(AdmUserSvc::reset_password(id, operator_id).await?))
}

/// # 新建用户后补生成初始口令
///
/// 新建时登录口令留空的服务端会先塞一条临时随机口令；页面拿到新建的用户 ID 后
/// 调本接口，按当前规则真正生成并把明文展示给管理员。
#[utoipa::path(
    post,
    path = "/adm/user/{id}/init-password",
    params(("id" = u64, Path, description = "用户 ID")),
    responses((status = OK, description = "初始口令已生成"))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn init_password(
    headers: HeaderMap,
    Path(id): Path<u64>,
) -> Result<Json<Ro<AdmInitPasswordVo>>, CtrlError> {
    let operator_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    Ok(Json(AdmUserSvc::generate_init_password(id, operator_id).await?))
}

/// # 读取初始密码生成规则
#[utoipa::path(
    get,
    path = "/adm/user/init-password-rule",
    responses((status = OK, description = "规则读取成功"))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn get_init_password_rule() -> Result<Json<Ro<AdmInitPasswordRuleVo>>, CtrlError> {
    Ok(Json(AdmUserSvc::init_password_rule().await?))
}

/// # 保存初始密码生成规则
#[utoipa::path(
    put,
    path = "/adm/user/init-password-rule",
    request_body = AdmInitPasswordRuleDto,
    responses((status = OK, description = "规则保存成功"))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn save_init_password_rule(
    headers: HeaderMap,
    axum::Json(dto): axum::Json<AdmInitPasswordRuleDto>,
) -> Result<Json<Ro<AdmInitPasswordRuleVo>>, CtrlError> {
    let operator_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    Ok(Json(AdmUserSvc::save_init_password_rule(dto, operator_id).await?))
}
