//! # 聚合应用菜单引用路由
//!
//! 三个路径，与 [`adm_menu_ref_ctrl`](crate::web::ctrl::adm_menu_ref_ctrl) 的处理器
//! 一一对应。挂在 `/adm/menu` 下面而不是新开一段：引用行就是 `adm_menu` 的一行，
//! 路径贴着资源走，权限点上也好按 `/adm/menu` 前缀一次性授予。
//!
//! 与 CRUD 的 `GET|DELETE /adm/menu/{id}` 不冲突：`ref` 是静态段，axum 里静态段
//! 优先于参数段，且 `POST /adm/menu/ref` 与 `POST /adm/menu/{save|upsert|sync}` 同层不同名。
//!
//! 整棵路由挂 Bearer 身份认证中间件（与 CRUD 路由一致）。

use crate::web::ctrl::adm_menu_ref_ctrl::{add, check, import, resync};
use axum::Router;
use axum::middleware::from_fn;
use axum::routing::{get, post};
use linkme::distributed_slice;
use robotech::web::ROUTER_SLICE;

#[distributed_slice(ROUTER_SLICE)]
static BUILD_MENU_REF_ROUTER_FN: fn() -> Router = build_menu_ref_router;

const _: () = {
    const SPECS: &[robotech::web::RouteSpec] = &[
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/menu/ref",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/menu/ref/import",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/menu/ref/resync",
        },
        robotech::web::RouteSpec {
            method: "GET",
            template: "/adm/menu/ref/check",
        },
    ];
    #[linkme::distributed_slice(robotech::web::ROUTE_SPEC_SLICE)]
    static SPEC_ENTRY: fn() -> &'static [robotech::web::RouteSpec] = || SPECS;
};

fn build_menu_ref_router() -> Router {
    Router::new()
        .route("/adm/menu/ref", post(add))
        .route("/adm/menu/ref/import", post(import))
        .route("/adm/menu/ref/resync", post(resync))
        .route("/adm/menu/ref/check", get(check))
        .layer(from_fn(crate::web::auth::require_auth))
}
