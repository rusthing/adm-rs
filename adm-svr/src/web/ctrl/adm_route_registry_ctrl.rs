//! # 路由注册对账 / 白名单控制器
//!
//! 权限数据只从各仓 `data/` 经 `perm-sync` 写入；这里不提供声明文件导入。
//! 这些是内网管理面接口，不服务浏览器。
//!
//! 网关快照不走 HTTP：adm 变更后写 Redis，网关读取并订阅通知，见
//! `utils::adm_authz_snapshot` 与 gatex 仓库 `doc/authz-snapshot-contract.md`。

use crate::svc::{
    AdmRouteRegistrySvc, AuthnWhitelistQuery, AuthnWhitelistToggle, AuthnWhitelistView,
    RouteInspectQuery, RouteInspectResult,
};
use axum::{Json, extract::Query};
use robotech::api::Ro;
use robotech::web::CtrlError;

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

/// # 查询免授权白名单
#[allow(clippy::result_large_err)]
pub async fn list_authn_whitelist(
    Query(query): Query<AuthnWhitelistQuery>,
) -> Result<Json<Ro<Vec<AuthnWhitelistView>>>, CtrlError> {
    Ok(Json(
        Ro::success("查询免授权白名单成功".to_string())
            .extra(Some(AdmRouteRegistrySvc::list_authn_whitelist(query).await?)),
    ))
}

/// # 停用白名单条目
#[allow(clippy::result_large_err)]
pub async fn disable_authn_whitelist(
    Json(toggle): Json<AuthnWhitelistToggle>,
) -> Result<Json<Ro<AuthnWhitelistView>>, CtrlError> {
    Ok(Json(
        Ro::success("免授权白名单已停用".to_string())
            .extra(Some(AdmRouteRegistrySvc::set_authn_whitelist_enabled(toggle, false).await?)),
    ))
}

/// # 恢复白名单条目
#[allow(clippy::result_large_err)]
pub async fn enable_authn_whitelist(
    Json(toggle): Json<AuthnWhitelistToggle>,
) -> Result<Json<Ro<AuthnWhitelistView>>, CtrlError> {
    Ok(Json(
        Ro::success("免授权白名单已恢复".to_string())
            .extra(Some(AdmRouteRegistrySvc::set_authn_whitelist_enabled(toggle, true).await?)),
    ))
}
