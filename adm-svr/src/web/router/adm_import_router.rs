//! # 通用列表导入代理路由
//!
//! 业务端点（模板 / 上传 / 预览 / 发起 / 状态 / 错误下载）挂 `require_auth`，只要求登录；
//! 回调端点 `/adm/import/callback/{token}` 不挂 `require_auth`（IEH 回调不带登录态），
//! 凭 URL 里的随机 token 鉴权，登记为 `public`。

use crate::svc::MAX_UPLOAD_BYTES;
use crate::web::ctrl::adm_import_ctrl::*;
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware::from_fn;
use axum::routing::{get, post};
use linkme::distributed_slice;
use robotech::web::ROUTER_SLICE;

#[distributed_slice(ROUTER_SLICE)]
static BUILD_IMPORT_ROUTER_FN: fn() -> Router = build_import_router;

const _: () = {
    const SPECS: &[robotech::web::RouteSpec] = &[
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/import/template",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/import/upload",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/import/preview",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/import/run",
        },
        robotech::web::RouteSpec {
            method: "GET",
            template: "/adm/import/run/{id}",
        },
        robotech::web::RouteSpec {
            method: "GET",
            template: "/adm/import/run/{id}/errors/download",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/import/callback/{token}",
        },
    ];
    #[linkme::distributed_slice(robotech::web::ROUTE_SPEC_SLICE)]
    static SPEC_ENTRY: fn() -> &'static [robotech::web::RouteSpec] = || SPECS;
};

fn build_import_router() -> Router {
    let authed = Router::new()
        .route("/adm/import/template", post(import_template))
        .route(
            "/adm/import/upload",
            post(import_upload).layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES + 1024 * 1024)),
        )
        .route("/adm/import/preview", post(import_preview))
        .route("/adm/import/run", post(import_run))
        .route("/adm/import/run/{id}", get(import_run_status))
        .route(
            "/adm/import/run/{id}/errors/download",
            get(import_run_errors),
        )
        .layer(from_fn(crate::web::auth::require_auth));
    let callback = Router::new()
        .route("/adm/import/callback/{token}", post(import_callback))
        .layer(DefaultBodyLimit::max(8 * 1024 * 1024));
    authed.merge(callback)
}
