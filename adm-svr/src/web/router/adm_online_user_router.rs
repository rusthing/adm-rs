//! # 在线用户路由
//!
//! `/adm/online-user` 下的查询、强制下线与上限设置。整棵路由挂
//! [`crate::web::auth::require_auth`]，与其它自定义端点写法一致。
//!
//! 路径形状说明：`/page`、`/stats`、`/limit` 是静态段，`/user/{id}` 与 `/{id}`
//! 是参数段。静态段优先匹配，所以 `/adm/online-user/page` 不会落到 `/{id}` 上。

use crate::web::ctrl::adm_online_user_ctrl::*;
use axum::Router;
use axum::middleware::from_fn;
use axum::routing::{delete, get};
use linkme::distributed_slice;
use robotech::web::ROUTER_SLICE;

/// 注册到框架路由表
#[distributed_slice(ROUTER_SLICE)]
static BUILD_ONLINE_USER_ROUTER_FN: fn() -> Router = build_online_user_router;

const _: () = {
    const SPECS: &[robotech::web::RouteSpec] = &[
        robotech::web::RouteSpec {
            method: "GET",
            template: "/adm/online-user/page",
        },
        robotech::web::RouteSpec {
            method: "GET",
            template: "/adm/online-user/stats",
        },
        robotech::web::RouteSpec {
            method: "GET",
            template: "/adm/online-user/limit",
        },
        robotech::web::RouteSpec {
            method: "PUT",
            template: "/adm/online-user/limit",
        },
        robotech::web::RouteSpec {
            method: "GET",
            template: "/adm/online-user/user/{id}/limit",
        },
        robotech::web::RouteSpec {
            method: "PUT",
            template: "/adm/online-user/user/{id}/limit",
        },
        robotech::web::RouteSpec {
            method: "DELETE",
            template: "/adm/online-user/{id}",
        },
        robotech::web::RouteSpec {
            method: "DELETE",
            template: "/adm/online-user/user/{id}",
        },
    ];
    #[linkme::distributed_slice(robotech::web::ROUTE_SPEC_SLICE)]
    static SPEC_ENTRY: fn() -> &'static [robotech::web::RouteSpec] = || SPECS;
};

fn build_online_user_router() -> Router {
    Router::new()
        .route("/adm/online-user/page", get(page))
        .route("/adm/online-user/stats", get(stats))
        .route("/adm/online-user/limit", get(get_limit).put(save_limit))
        .route(
            "/adm/online-user/user/{id}/limit",
            get(get_user_limit).put(save_user_limit),
        )
        .route("/adm/online-user/user/{id}", delete(kick_user))
        .route("/adm/online-user/{id}", delete(kick))
        .layer(from_fn(crate::web::auth::require_auth))
}
