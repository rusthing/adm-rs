//! # 路由访问策略导入 / 白名单 / 对账控制器
//!
//! 服务不再上报路由；访问策略与免授权白名单来自声明文件，由 adm 导入。
//! 这些是内网管理面接口，不服务浏览器。
//!
//! 网关快照不走 HTTP：adm 变更后写 Redis，网关读取并订阅通知，见
//! `utils::adm_authz_snapshot` 与 gatex 仓库 `doc/authz-snapshot-contract.md`。

use crate::svc::{
    AdmRouteRegistrySvc, AuthnWhitelistQuery, AuthnWhitelistToggle, AuthnWhitelistView,
    RouteInspectQuery, RouteInspectResult, RoutePolicyImportResult,
};
use axum::{Json, extract::Query};
use robotech::api::Ro;
use robotech::web::CtrlError;
use serde::Deserialize;

/// 导入入参：声明文件目录
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRequest {
    /// 目录路径；默认 `config/route-policies`
    #[serde(default)]
    pub dir: Option<String>,
    /// 单文件内容（可选）；给出时优先于目录
    #[serde(default)]
    pub yaml: Option<String>,
}

/// # 从声明文件导入
#[allow(clippy::result_large_err)]
pub async fn import(
    Json(request): Json<ImportRequest>,
) -> Result<Json<Ro<Vec<RoutePolicyImportResult>>>, CtrlError> {
    let results = match request.yaml {
        Some(yaml) => vec![AdmRouteRegistrySvc::import_yaml(&yaml, &[]).await?],
        None => {
            let dir = request
                .dir
                .filter(|dir| !dir.trim().is_empty())
                .unwrap_or_else(|| "config/route-policies".to_string());
            AdmRouteRegistrySvc::import_dir(&dir).await?
        }
    };
    Ok(Json(
        Ro::success("路由访问策略导入完成".to_string()).extra(Some(results)),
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
