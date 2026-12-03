//! # 服务路由注册 / 对账控制器
//!
//! 三个内部接口，不经过用户鉴权：
//! * `POST /adm/route-registry/report`：服务启动或构建期上报真实路由；
//! * `GET /adm/route-registry/snapshot`：网关加载权限快照；
//! * `GET /adm/route-registry/inspect`：管理面按路径/URN 查询注册与启用状态。
//!
//! 信任边界仍在 K8s / overlay 内网：这些接口不服务浏览器，也不接受客户端
//! 伪造身份；鉴权与权限判定在网关执行，adm 只做权限事实与对账。

use crate::svc::{
    AdmRouteRegistrySvc, RouteInspectQuery, RouteInspectResult, RouteReportDto, RouteReportResult,
    RouteSnapshot,
};
use axum::{Json, extract::Query};
use robotech::api::Ro;
use robotech::web::CtrlError;

/// # 上报服务路由并触发对账
#[allow(clippy::result_large_err)]
pub async fn report(
    Json(dto): Json<RouteReportDto>,
) -> Result<Json<Ro<RouteReportResult>>, CtrlError> {
    Ok(Json(
        Ro::success("路由上报成功".to_string()).extra(Some(AdmRouteRegistrySvc::report(dto).await?)),
    ))
}

/// # 获取网关鉴权快照
#[allow(clippy::result_large_err)]
pub async fn snapshot() -> Result<Json<Ro<RouteSnapshot>>, CtrlError> {
    Ok(Json(
        Ro::success("获取路由权限快照成功".to_string())
            .extra(Some(AdmRouteRegistrySvc::snapshot().await?)),
    ))
}

/// # 按路径 / URN 查询路由注册与启用状态
#[allow(clippy::result_large_err)]
pub async fn inspect(
    Query(query): Query<RouteInspectQuery>,
) -> Result<Json<Ro<RouteInspectResult>>, CtrlError> {
    Ok(Json(
        Ro::success("查询路由注册状态成功".to_string())
            .extra(Some(AdmRouteRegistrySvc::inspect(query).await?)),
    ))
}
