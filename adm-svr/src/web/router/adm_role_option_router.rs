//! # 桌面布局角色选项路由

use crate::web::ctrl::adm_role_option_ctrl::desktop_layout_options;
use axum::Router;
use axum::middleware::from_fn;
use axum::routing::get;
use linkme::distributed_slice;
use robotech::web::{ROUTER_SLICE, RouteSpec};

#[distributed_slice(ROUTER_SLICE)]
static BUILD_ROLE_OPTION_ROUTER_FN: fn() -> Router = build_role_option_router;

const _: () = {
    const SPECS: &[RouteSpec] = &[RouteSpec {
        method: "GET",
        template: "/adm/role/options/desktop-layout",
    }];
    #[distributed_slice(robotech::web::ROUTE_SPEC_SLICE)]
    static SPEC_ENTRY: fn() -> &'static [RouteSpec] = || SPECS;
};

fn build_role_option_router() -> Router {
    Router::new()
        .route(
            "/adm/role/options/desktop-layout",
            get(desktop_layout_options),
        )
        .layer(from_fn(crate::web::auth::require_auth))
}
