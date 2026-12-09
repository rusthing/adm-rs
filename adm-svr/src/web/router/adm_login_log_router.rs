// # 登录日志路由（只读）
//
// `/adm/login-log` 下只注册查询接口，与
// [`AdmLoginLogCtrl`](crate::web::ctrl::adm_login_log_ctrl) 的 GET 处理器对应。
// 写接口（save / upsert / sync / add / modify / delete）不注册，日志不可被改写。
// 整棵路由树挂 Bearer 鉴权中间件。
crate::adm_readonly_router!("/adm/login-log", adm_login_log_ctrl);

// 只读宏不支持附加手写路由；目录接口单独挂同一鉴权中间件并注册路由事实。
#[linkme::distributed_slice(robotech::web::ROUTER_SLICE)]
static BUILD_USER_DIRECTORY_ROUTER_FN: fn() -> axum::Router = build_user_directory_router;

#[linkme::distributed_slice(robotech::web::ROUTE_SPEC_SLICE)]
static USER_DIRECTORY_SPEC: fn() -> &'static [robotech::web::RouteSpec] = || {
    &[robotech::web::RouteSpec {
        method: "GET",
        template: "/adm/login-log/user-directory",
    }]
};

fn build_user_directory_router() -> axum::Router {
    axum::Router::new()
        .route(
            "/adm/login-log/user-directory",
            axum::routing::get(crate::web::ctrl::adm_login_log_ctrl::user_directory),
        )
        .layer(axum::middleware::from_fn(crate::web::auth::require_auth))
}
