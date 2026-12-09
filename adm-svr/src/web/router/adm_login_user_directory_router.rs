//! 登录日志页用户目录投影路由。
//!
//! 单独成文件：权限覆盖测试会展开 `adm_readonly_router!` 所在文件的宏路由并
//! 跳过普通 `.route()` 解析，附加手写路由与宏混放会形成测试盲区。

use crate::web::ctrl::adm_login_log_ctrl::user_directory;
use axum::Router;
use axum::middleware::from_fn;
use axum::routing::get;
use linkme::distributed_slice;
use robotech::web::ROUTER_SLICE;

#[distributed_slice(ROUTER_SLICE)]
static BUILD_LOGIN_USER_DIRECTORY_ROUTER_FN: fn() -> Router = build_router;

const _: () = {
    const SPECS: &[robotech::web::RouteSpec] = &[robotech::web::RouteSpec {
        method: "GET",
        template: "/adm/login-log/user-directory",
    }];

    #[linkme::distributed_slice(robotech::web::ROUTE_SPEC_SLICE)]
    static SPEC_ENTRY: fn() -> &'static [robotech::web::RouteSpec] = || SPECS;
};

fn build_router() -> Router {
    Router::new()
        .route("/adm/login-log/user-directory", get(user_directory))
        .layer(from_fn(crate::web::auth::require_auth))
}
