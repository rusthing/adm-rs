//! 应用访问认证路由。全部经过 adm 登录与接口权限中间件；
//! gatex 内部解析接口在独立内部监听器/服务鉴权完成后再挂载。

use crate::web::ctrl::adm_app_access_ctrl::*;
use axum::Router;
use axum::middleware::from_fn;
use axum::routing::{delete, get, put};
use linkme::distributed_slice;
use robotech::web::{ROUTER_SLICE, RouteSpec};

#[distributed_slice(ROUTER_SLICE)]
static BUILD_APP_ACCESS_ROUTER_FN: fn() -> Router = build_app_access_router;

const SPECS: &[RouteSpec] = &[
    RouteSpec {
        method: "GET",
        template: "/adm/app/{id}/access",
    },
    RouteSpec {
        method: "PUT",
        template: "/adm/app/{id}/access/config",
    },
    RouteSpec {
        method: "PUT",
        template: "/adm/app/{id}/access/shared",
    },
    RouteSpec {
        method: "PUT",
        template: "/adm/app/{id}/access/shared-v2",
    },
    RouteSpec {
        method: "GET",
        template: "/adm/my/app-access",
    },
    RouteSpec {
        method: "PUT",
        template: "/adm/my/app-access/{app_id}",
    },
    RouteSpec {
        method: "PUT",
        template: "/adm/my/app-access/{app_id}/credential",
    },
    RouteSpec {
        method: "DELETE",
        template: "/adm/my/app-access/{app_id}",
    },
    RouteSpec {
        method: "DELETE",
        template: "/adm/my/app-access/{app_id}/credential",
    },
];

const _: () = {
    #[linkme::distributed_slice(robotech::web::ROUTE_SPEC_SLICE)]
    static SPEC_ENTRY: fn() -> &'static [RouteSpec] = || SPECS;
};

fn build_app_access_router() -> Router {
    let user_routes = Router::new()
        .route("/adm/app/{id}/access", get(admin_status))
        .route("/adm/app/{id}/access/config", put(save_config))
        .route("/adm/app/{id}/access/shared", put(save_shared))
        .route("/adm/app/{id}/access/shared-v2", put(save_shared_v2))
        .route("/adm/my/app-access", get(my_status))
        .route("/adm/my/app-access/{app_id}", put(save_my))
        .route("/adm/my/app-access/{app_id}/credential", put(save_my_v2))
        .route(
            "/adm/my/app-access/{app_id}/credential",
            delete(delete_my_v2),
        )
        .route("/adm/my/app-access/{app_id}", delete(delete_my))
        .layer(from_fn(crate::web::auth::require_auth));

    let gatex_internal = Router::new()
        .route(
            "/internal/app-credential/resolve",
            axum::routing::post(resolve_internal),
        )
        .layer(from_fn(
            crate::web::app_credential_internal_auth::verify_gatex_request,
        ));
    let uiam_internal = Router::new()
        .route(
            "/internal/app-credential/validate-bindings",
            axum::routing::post(validate_bindings_internal),
        )
        .layer(from_fn(
            crate::web::app_credential_internal_auth::verify_uiam_request,
        ));
    let internal_routes = gatex_internal.merge(uiam_internal);

    user_routes.merge(internal_routes)
}
