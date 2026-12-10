// 登录失败日志：只注册前端实际使用的分页检索端点。
// 与登录成功会话表一样挂鉴权中间件，不开放任何写接口。

use axum::{Router, routing::get};
use linkme::distributed_slice;
use robotech::web::{ROUTE_SPEC_SLICE, ROUTER_SLICE, RouteSpec};

#[distributed_slice(ROUTER_SLICE)]
static BUILD_LOGIN_FAIL_LOG_ROUTER_FN: fn() -> Router = build_router;

#[distributed_slice(ROUTE_SPEC_SLICE)]
static LOGIN_FAIL_LOG_SPEC: fn() -> &'static [RouteSpec] = || {
    &[RouteSpec {
        method: "GET",
        template: "/adm/login-fail-log/search/page",
    }]
};

fn build_router() -> Router {
    Router::new()
        .route(
            "/adm/login-fail-log/search/page",
            get(crate::web::ctrl::adm_login_fail_log_ctrl::search_page),
        )
        .layer(axum::middleware::from_fn(crate::web::auth::require_auth))
}
