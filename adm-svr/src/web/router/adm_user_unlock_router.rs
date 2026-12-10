//! # 用户解锁路由
//!
//! `POST /adm/user/{id}/unlock`。与用户 CRUD 路由分开，避免和
//! `#[router(crud)]` 生成的路由挤在同一棵树。
//!
//! 与 CRUD 接口保持一致：整棵路由挂 [`crate::web::auth::require_auth`]，由中间件
//! 校验身份、算数据范围、做接口级授权；`dev-bypass` 下用户固定为系统账号 `0`。
//! 框架的 `#[router]` 挂不了 layer，所以这里手写 `Router`（与首页路由同一写法）。

use crate::web::ctrl::adm_user_unlock_ctrl::*;
use axum::Router;
use axum::middleware::from_fn;
use axum::routing::post;
use linkme::distributed_slice;
use robotech::web::ROUTER_SLICE;

/// 注册到框架路由表
#[distributed_slice(ROUTER_SLICE)]
static BUILD_USER_UNLOCK_ROUTER_FN: fn() -> Router = build_user_unlock_router;

const _: () = {
    const SPECS: &[robotech::web::RouteSpec] = &[robotech::web::RouteSpec {
        method: "POST",
        template: "/adm/user/{id}/unlock",
    }];
    #[linkme::distributed_slice(robotech::web::ROUTE_SPEC_SLICE)]
    static SPEC_ENTRY: fn() -> &'static [robotech::web::RouteSpec] = || SPECS;
};

fn build_user_unlock_router() -> Router {
    Router::new()
        .route("/adm/user/{id}/unlock", post(unlock))
        .layer(from_fn(crate::web::auth::require_auth))
}
