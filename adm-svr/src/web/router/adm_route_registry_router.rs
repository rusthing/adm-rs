// # 路由注册对账 / 白名单路由
//
// 这里按**接口性质**拆成两个 router，而不是按"方便"一刀切：
//
// ## 机器口（`inspect` / `rows`）
//
// 供 uiam 契约目录（`[api.adm] type = "MicroSvc"` 内网直连）与运维脚本导出登记表。
// 性质等同"服务间内部数据接口"，与各服务框架自带的 `/{svc}/openapi.json` 同级：
// 都不在内网做身份校验，也都不进权限树。
//
// 网关侧声明为 `deny`：**机器口不进入网关面**。`deny` 在 off/audit/enforce 三种模式下
// 都是直接拒绝（`gatex_proxy` 的 deny 分支在认证之前返回），能改网关鉴权松紧的数据
// 因此不会落在"任何登录用户都能调"的位置。
//
// ## 人工口（`authn-whitelist` 的查询与开关）
//
// 这是**人改网关鉴权松紧**的高危写操作，必须可治理、可审计，所以：
// * 网关侧声明 `authz`，绑「路由白名单 / 查询、修改」两个权限点；
// * 服务侧挂 [`crate::web::auth::require_auth`]，与 adm 其它业务 router 一致 ——
//   只做网关声明是不够的，那样直连服务端口仍能在无身份、无数据范围、无审计的情况下
//   改白名单；挂上中间件后直连缺 `X-User-Id` 直接 401，写操作还会进 op_log。
//
// 将来给 adm-web 加页面就直接用人工口；不要把机器口放宽成 `authn`/`authz` 暴露出去。
use crate::web::ctrl::adm_route_registry_ctrl::{
    disable_authn_whitelist, enable_authn_whitelist, inspect, list_authn_whitelist, rows,
};
use axum::{
    Router,
    middleware::from_fn,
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
    // 机器口：不加身份中间件，直连可读，网关不转发
    let machine = Router::new()
        .route("/adm/route-registry/inspect", get(inspect))
        .route("/adm/route-registry/rows", get(rows));

    // 人工口：身份 + 数据范围 + 接口级授权 + 写操作审计
    let admin = Router::new()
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
        .layer(from_fn(crate::web::auth::require_auth));

    machine.merge(admin)
}
