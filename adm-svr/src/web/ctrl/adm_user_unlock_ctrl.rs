//! # 用户解锁控制器
//!
//! 管理端手工解锁 `POST /adm/user/{id}/unlock`：只允许解锁、不允许加锁，
//! 解锁原因必填并回填到 `adm_lock_log.unlock_reason`。
//!
//! 身份、数据范围、接口级授权都在路由上的 `require_auth` 中间件里做完；
//! 处理器只从 `X-User-Id` 取操作者 ID 写审计列。

use crate::dto::AdmUserUnlockDto;
use crate::svc::AdmUserSvc;
use crate::web::auth::current_user_id;
use axum::debug_handler;
use axum::extract::Path;
use axum::http::HeaderMap;
use axum::response::Json;
use robotech::api::Ro;
use robotech::web::CtrlError;

/// # 手工解锁用户
///
/// ## 路径参数
/// * `id` - 目标用户 ID
///
/// ## 请求头
/// * `X-User-Id` - 由 `require_auth` 中间件校验后注入；缺失返回 HTTP 401 + `ADM00005`
///
/// ## 请求体
/// * `AdmUserUnlockDto` - 解锁原因
///
/// ## 返回值
/// * `Ro<()>` - 解锁成功
/// * HTTP 401 + `ADM00005` - 未登录（中间件返回）
/// * HTTP 403 + `ADM00011` - 无权限点（`authz = "enforce"` 时）
#[utoipa::path(
    post,
    path = "/adm/user/{id}/unlock",
    params(
        ("id" = u64, Path, description = "用户 ID")
    ),
    request_body = AdmUserUnlockDto,
    responses((status = OK, description = "解锁成功"))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn unlock(
    headers: HeaderMap,
    Path(id): Path<u64>,
    Json(dto): Json<AdmUserUnlockDto>,
) -> Result<Json<Ro<()>>, CtrlError> {
    // 身份、数据范围、接口级授权都由路由上的 require_auth 中间件保证，
    // 这里只取操作者 ID 写审计列。
    let operator_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    Ok(Json(
        AdmUserSvc::unlock(id, dto.unlock_reason, operator_id).await?,
    ))
}
