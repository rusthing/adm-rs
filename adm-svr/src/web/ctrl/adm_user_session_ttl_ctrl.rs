//! # 用户会话有效期控制器
//!
//! 管理端保存 `PUT /adm/user/{id}/session-ttl`：按账号覆盖会话硬上限与空闲超时，
//! 传 `null` 清空覆盖、回落全局默认。
//!
//! 身份、数据范围、接口级授权都在路由上的 `require_auth` 中间件里做完；
//! 处理器只从 `X-User-Id` 取操作者 ID 写审计列。

use crate::dto::AdmUserSessionTtlDto;
use crate::svc::AdmUserSvc;
use crate::web::auth::current_user_id;
use axum::debug_handler;
use axum::extract::Path;
use axum::http::HeaderMap;
use axum::response::Json;
use robotech::api::Ro;
use robotech::web::CtrlError;

/// # 保存账号专属会话有效期
///
/// ## 路径参数
/// * `id` - 目标用户 ID
///
/// ## 请求头
/// * `X-User-Id` - 由 `require_auth` 中间件校验后注入；缺失返回 HTTP 401 + `ADM00005`
///
/// ## 请求体
/// * `AdmUserSessionTtlDto` - 硬上限 / 空闲超时（毫秒），null = 跟随全局
///
/// ## 返回值
/// * `Ro<()>` - 保存成功
/// * HTTP 401 + `ADM00005` - 未登录（中间件返回）
/// * HTTP 403 + `ADM00011` - 无权限点（`authz = "enforce"` 时）
#[utoipa::path(
    put,
    path = "/adm/user/{id}/session-ttl",
    params(
        ("id" = u64, Path, description = "用户 ID")
    ),
    request_body = AdmUserSessionTtlDto,
    responses((status = OK, description = "保存成功"))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn save_session_ttl(
    headers: HeaderMap,
    Path(id): Path<u64>,
    Json(dto): Json<AdmUserSessionTtlDto>,
) -> Result<Json<Ro<()>>, CtrlError> {
    let operator_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    Ok(Json(
        AdmUserSvc::save_session_ttl(id, dto.session_ttl_ms, dto.session_idle_ms, operator_id)
            .await?,
    ))
}
