//! # 应用目录路由（只读）
//!
//! 与 CRUD 的 `/adm/app/*` 互补：这里只有一个路径，`GET /adm/app/directory`，
//! 返回消费方渲染桌面图标所需的最小字段。路径多一段，与 CRUD 的 `/{id}`
//! 不冲突（静态段优先于参数段）。
//!
//! 整棵路由挂 Bearer 身份认证中间件（与 CRUD 路由一致）。

use crate::web::ctrl::adm_app_directory_ctrl::directory;
use axum::Router;
use axum::middleware::from_fn;
use axum::routing::get;
use linkme::distributed_slice;
use robotech::web::ROUTER_SLICE;

#[distributed_slice(ROUTER_SLICE)]
static BUILD_APP_DIRECTORY_ROUTER_FN: fn() -> Router = build_app_directory_router;

const _: () = {
    const SPECS: &[robotech::web::RouteSpec] = &[robotech::web::RouteSpec {
        method: "GET",
        template: "/adm/app/directory",
    }];
    #[linkme::distributed_slice(robotech::web::ROUTE_SPEC_SLICE)]
    static SPEC_ENTRY: fn() -> &'static [robotech::web::RouteSpec] = || SPECS;
};

fn build_app_directory_router() -> Router {
    Router::new()
        .route("/adm/app/directory", get(directory))
        .layer(from_fn(crate::web::auth::require_auth))
}
