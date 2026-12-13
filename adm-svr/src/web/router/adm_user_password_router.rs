//! # 用户口令管理路由
//!
//! 与用户 CRUD 路由分开，避免和 `#[router(crud)]` 生成的路由挤在同一棵树：
//! * `POST /adm/user/{id}/reset-password`
//! * `POST /adm/user/{id}/init-password`
//! * `GET|PUT /adm/user/init-password-rule`
//!
//! 与 CRUD 接口保持一致：整棵路由挂 [`crate::web::auth::require_auth`]，由中间件
//! 校验身份、算数据范围、做接口级授权；`dev-bypass` 下用户固定为系统账号 `0`。
//! 框架的 `#[router]` 挂不了 layer，所以这里手写 `Router`（与首页路由同一写法）。

use crate::web::ctrl::adm_user_password_ctrl::*;
use axum::Router;
use axum::middleware::from_fn;
use axum::routing::{get, post};
use linkme::distributed_slice;
use robotech::web::ROUTER_SLICE;

/// 注册到框架路由表
#[distributed_slice(ROUTER_SLICE)]
static BUILD_USER_PASSWORD_ROUTER_FN: fn() -> Router = build_user_password_router;

const _: () = {
    const SPECS: &[robotech::web::RouteSpec] = &[
        robotech::web::RouteSpec {
            method: "GET",
            template: "/adm/user/init-password-rule",
        },
        robotech::web::RouteSpec {
            method: "PUT",
            template: "/adm/user/init-password-rule",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/user/{id}/init-password",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/user/{id}/reset-password",
        },
    ];
    #[linkme::distributed_slice(robotech::web::ROUTE_SPEC_SLICE)]
    static SPEC_ENTRY: fn() -> &'static [robotech::web::RouteSpec] = || SPECS;
};

fn build_user_password_router() -> Router {
    Router::new()
        .route(
            "/adm/user/init-password-rule",
            get(get_init_password_rule).put(save_init_password_rule),
        )
        .route("/adm/user/{id}/init-password", post(init_password))
        .route("/adm/user/{id}/reset-password", post(reset_password))
        .layer(from_fn(crate::web::auth::require_auth))
}
