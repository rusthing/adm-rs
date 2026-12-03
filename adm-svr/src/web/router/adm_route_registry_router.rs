// # 服务路由注册 / 对账路由
//
// 三个内部接口刻意不挂 `require_auth`：
// * 服务上报发生在启动/构建期，没有用户会话；
// * 网关加载快照同样没有用户令牌；
// * inspect 是管理面排障入口，只在内网暴露。
// 信任边界与 `/sync` 内部复制入口一致。
use crate::web::ctrl::adm_route_registry_ctrl::{inspect, report, snapshot};
use axum::{
    Router,
    routing::{get, post},
};
use linkme::distributed_slice;
use robotech::web::ROUTER_SLICE;

#[distributed_slice(ROUTER_SLICE)]
static BUILD_ROUTER_FN: fn() -> Router = build_router;

fn build_router() -> Router {
    Router::new()
        .route("/adm/route-registry/report", post(report))
        .route("/adm/route-registry/snapshot", get(snapshot))
        .route("/adm/route-registry/inspect", get(inspect))
}
