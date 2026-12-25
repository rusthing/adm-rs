//! # 审计日志导出与用户批量启停路由
//!
//! 只注册写操作路由，全部挂 `require_auth`；接口级授权由路由 URN 与权限表决定。

use crate::web::ctrl::adm_export_ctrl::*;
use crate::web::ctrl::adm_user_batch_ctrl::*;
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware::from_fn;
use axum::routing::post;
use linkme::distributed_slice;
use robotech::web::ROUTER_SLICE;

#[distributed_slice(ROUTER_SLICE)]
static BUILD_EXPORT_ROUTER_FN: fn() -> Router = build_export_router;

const _: () = {
    const SPECS: &[robotech::web::RouteSpec] = &[
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/op-log/export",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/login-log/export",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/login-fail-log/export",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/lock-log/export",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/user/batch-enabled",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/export/render",
        },
    ];
    #[linkme::distributed_slice(robotech::web::ROUTE_SPEC_SLICE)]
    static SPEC_ENTRY: fn() -> &'static [robotech::web::RouteSpec] = || SPECS;
};

fn build_export_router() -> Router {
    Router::new()
        .route("/adm/op-log/export", post(op_log_export))
        .route("/adm/login-log/export", post(login_log_export))
        .route("/adm/login-fail-log/export", post(login_fail_log_export))
        .route("/adm/lock-log/export", post(lock_log_export))
        .route("/adm/user/batch-enabled", post(batch_enabled))
        .route(
            "/adm/export/render",
            post(ui_export_render).layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
        )
        .layer(from_fn(crate::web::auth::require_auth))
}
