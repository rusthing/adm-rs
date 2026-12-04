// # 路由访问策略导入 / 白名单 / 对账路由
//
// 内网管理面入口，不挂 `require_auth`；访问策略与白名单由声明文件导入，
// 服务不再自报。网关快照走 Redis，不经过这些接口。
use crate::web::ctrl::adm_route_registry_ctrl::{
    disable_authn_whitelist, enable_authn_whitelist, import, inspect, list_authn_whitelist,
};
use axum::{
    Router,
    routing::{get, post},
};
use linkme::distributed_slice;
use robotech::web::ROUTER_SLICE;

#[distributed_slice(ROUTER_SLICE)]
static BUILD_ROUTER_FN: fn() -> Router = build_router;

const _: () = {
    const SPECS: &[robotech::web::RouteSpec] = &[
        robotech::web::RouteSpec { method: "POST", template: "/adm/route-registry/import" },
        robotech::web::RouteSpec { method: "GET", template: "/adm/route-registry/inspect" },
        robotech::web::RouteSpec { method: "GET", template: "/adm/route-registry/authn-whitelist" },
        robotech::web::RouteSpec { method: "POST", template: "/adm/route-registry/authn-whitelist/disable" },
        robotech::web::RouteSpec { method: "POST", template: "/adm/route-registry/authn-whitelist/enable" },
    ];
    #[linkme::distributed_slice(robotech::web::ROUTE_SPEC_SLICE)]
    static SPEC_ENTRY: fn() -> &'static [robotech::web::RouteSpec] = || SPECS;
};

fn build_router() -> Router {
    Router::new()
        .route("/adm/route-registry/import", post(import))
        .route("/adm/route-registry/inspect", get(inspect))
        .route(
            "/adm/route-registry/authn-whitelist",
            get(list_authn_whitelist),
        )
        .route(
            "/adm/route-registry/authn-whitelist/disable",
            post(disable_authn_whitelist),
        )
        .route(
            "/adm/route-registry/authn-whitelist/enable",
            post(enable_authn_whitelist),
        )
}
