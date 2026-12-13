//! # 在线用户控制器
//!
//! `/adm/online-user` 下的四个端点：
//!
//! ```text
//! GET    /adm/online-user/page        在线会话分页 + 汇总
//! GET    /adm/online-user/limit       读取同时在线数上限
//! PUT    /adm/online-user/limit       修改上限（0 = 不限制）
//! GET    /adm/online-user/user/{id}/limit   读取某账号的专属上限
//! PUT    /adm/online-user/user/{id}/limit   设置/删除某账号的专属上限
//! DELETE /adm/online-user/{id}        强制单条会话下线
//! DELETE /adm/online-user/user/{id}   强制某账号全部下线
//! ```
//!
//! 身份、数据范围、接口级授权都在路由上的 `require_auth` 中间件里做完；
//! 处理器只从 `X-User-Id` 取操作者 ID 写审计列。

use crate::dto::{AdmOnlineLimitDto, AdmOnlineUserQueryDto, AdmUserOnlineLimitDto};
use crate::svc::AdmOnlineSvc;
use crate::vo::{
    AdmOnlineLimitVo, AdmOnlineStatsVo, AdmOnlineUserPageVo, AdmUserOnlineLimitVo,
};
use crate::web::auth::current_user_id;
use axum::Json;
use axum::debug_handler;
use axum::extract::{Path, Query};
use axum::http::HeaderMap;
use robotech::api::{Ro, U64};
use robotech::web::CtrlError;

/// # 在线会话分页
///
/// ## 查询参数
/// * `keyword` - 账号 / 昵称 / 登录 IP / 会话 ID
/// * `clientType` - web / ios / android / pc / other
/// * `userId` - 只看某个账号
/// * `page` / `size` - 页码（从 1 开始）与每页条数（默认 20，最大 200）
///
/// ## 返回值
/// * `Ro<AdmOnlineUserPageVo>` - 分页明细 + 汇总
#[utoipa::path(
    get,
    path = "/adm/online-user/page",
    responses((status = OK, body = Ro<AdmOnlineUserPageVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn page(
    Query(dto): Query<AdmOnlineUserQueryDto>,
) -> Result<Json<Ro<AdmOnlineUserPageVo>>, CtrlError> {
    Ok(Json(AdmOnlineSvc::page(dto).await?))
}

/// # 在线汇总
///
/// 与分页接口的 `stats` 同口径，供只需要数字的调用方使用。
#[utoipa::path(
    get,
    path = "/adm/online-user/stats",
    responses((status = OK, body = Ro<AdmOnlineStatsVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn stats() -> Result<Json<Ro<AdmOnlineStatsVo>>, CtrlError> {
    Ok(Json(AdmOnlineSvc::stats_only().await?))
}

/// # 读取在线数上限
#[utoipa::path(
    get,
    path = "/adm/online-user/limit",
    responses((status = OK, body = Ro<AdmOnlineLimitVo>))
)]
pub async fn get_limit() -> Json<Ro<AdmOnlineLimitVo>> {
    Json(Ro::success("查询成功".to_string()).extra(Some(AdmOnlineSvc::limit())))
}

/// # 修改在线数上限
///
/// ## 请求头
/// * `X-User-Id` - 由 `require_auth` 中间件校验后注入
///
/// ## 请求体
/// * `AdmOnlineLimitDto` - 两个上限，0 表示不限制
#[utoipa::path(
    put,
    path = "/adm/online-user/limit",
    request_body = AdmOnlineLimitDto,
    responses((status = OK, body = Ro<AdmOnlineLimitVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn save_limit(
    headers: HeaderMap,
    Json(dto): Json<AdmOnlineLimitDto>,
) -> Result<Json<Ro<AdmOnlineLimitVo>>, CtrlError> {
    let operator_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    Ok(Json(
        AdmOnlineSvc::save_limit(dto, operator_id).await?,
    ))
}

/// # 读取某账号的同时在线数上限
///
/// ## 路径参数
/// * `id` - 用户 ID
#[utoipa::path(
    get,
    path = "/adm/online-user/user/{id}/limit",
    params(("id" = u64, Path, description = "用户 ID")),
    responses((status = OK, body = Ro<AdmUserOnlineLimitVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn get_user_limit(
    Path(id): Path<u64>,
) -> Result<Json<Ro<AdmUserOnlineLimitVo>>, CtrlError> {
    Ok(Json(AdmOnlineSvc::user_limit(id).await?))
}

/// # 设置或删除某账号的同时在线数上限
///
/// 请求体 `maxOnlinePerUser` 为 `null` 表示删除专属配置、回到全局默认；数字
/// （含 0）表示写入或覆盖。
///
/// ## 路径参数
/// * `id` - 用户 ID
///
/// ## 请求头
/// * `X-User-Id` - 由 `require_auth` 中间件校验后注入
#[utoipa::path(
    put,
    path = "/adm/online-user/user/{id}/limit",
    params(("id" = u64, Path, description = "用户 ID")),
    request_body = AdmUserOnlineLimitDto,
    responses((status = OK, body = Ro<AdmUserOnlineLimitVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn save_user_limit(
    headers: HeaderMap,
    Path(id): Path<u64>,
    Json(dto): Json<AdmUserOnlineLimitDto>,
) -> Result<Json<Ro<AdmUserOnlineLimitVo>>, CtrlError> {
    let operator_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    Ok(Json(
        AdmOnlineSvc::save_user_limit(id, dto, operator_id).await?,
    ))
}

/// # 强制单条会话下线
///
/// ## 路径参数
/// * `id` - 会话 ID（= `adm_login_log.id`）
#[utoipa::path(
    delete,
    path = "/adm/online-user/{id}",
    params(("id" = u64, Path, description = "会话 ID")),
    responses((status = OK, body = Ro<bool>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn kick(
    headers: HeaderMap,
    Path(id): Path<u64>,
) -> Result<Json<Ro<bool>>, CtrlError> {
    let operator_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    Ok(Json(AdmOnlineSvc::kick(id, operator_id).await?))
}

/// # 强制某账号全部下线
///
/// ## 路径参数
/// * `id` - 用户 ID
///
/// ## 返回值
/// * `Ro<U64>` - 本次结束的会话条数
#[utoipa::path(
    delete,
    path = "/adm/online-user/user/{id}",
    params(("id" = u64, Path, description = "用户 ID")),
    responses((status = OK, body = Ro<U64>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn kick_user(
    headers: HeaderMap,
    Path(id): Path<u64>,
) -> Result<Json<Ro<U64>>, CtrlError> {
    let operator_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    Ok(Json(AdmOnlineSvc::kick_user(id, operator_id).await?))
}
