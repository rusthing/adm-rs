// # 路由注册对账 / 白名单路由
//
// 内网管理面入口，不挂 `require_auth`。权限数据只从各仓 `data/` 经
// `perm-sync` 写入，这里不再提供声明文件导入。网关快照走 Redis，不经过这些接口。
//
// 网关侧这五条声明为 `deny`：**管理面不进入网关面**。网关一律不转发（`deny` 在
// off/audit/enforce 三种模式下都是直接拒绝，不依赖模式），能改网关鉴权松紧的写操作
// 因此不会落在"任何登录用户都能调"的位置。调用方只有两类，都直连服务端口：
// uiam 的契约目录（`[api.adm] type = "MicroSvc"`）与 `perm-sync` / 运维脚本。
//
// 将来若要给 adm-web 加页面，把需要开放的那几条改成 `authz`、建权限点并给角色授权，
// 再改声明——不要直接把 `deny` 放宽成 `authn`。
use crate::web::ctrl::adm_route_registry_ctrl::{
    disable_authn_whitelist, enable_authn_whitelist, inspect, list_authn_whitelist, rows,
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
        robotech::web::RouteSpec {
            method: "GET",
            template: "/adm/route-registry/inspect",
        },
        robotech::web::RouteSpec {
            method: "GET",
            template: "/adm/route-registry/rows",
        },
        robotech::web::RouteSpec {
            method: "GET",
            template: "/adm/route-registry/authn-whitelist",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/route-registry/authn-whitelist/disable",
        },
        robotech::web::RouteSpec {
            method: "POST",
            template: "/adm/route-registry/authn-whitelist/enable",
        },
    ];
    #[linkme::distributed_slice(robotech::web::ROUTE_SPEC_SLICE)]
    static SPEC_ENTRY: fn() -> &'static [robotech::web::RouteSpec] = || SPECS;
};

fn build_router() -> Router {
    Router::new()
        .route("/adm/route-registry/inspect", get(inspect))
        .route("/adm/route-registry/rows", get(rows))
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
