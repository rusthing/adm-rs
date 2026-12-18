use robotech::macros::router;

/// # 认证路由
///
/// 不生成 CRUD：路径写死在这里，与
/// [`adm_auth_ctrl`](crate::web::ctrl::adm_auth_ctrl) 的处理器一一对应。
///
/// 登录与公钥不校验令牌；`logout` / `me` / `change-password` /
/// `change-audit-password` / `change-pay-password` / `verify-password` /
/// `verify-audit-password` 在处理器内自行校验身份（`X-User-Id` 或令牌），所以这棵
/// 路由树不挂统一鉴权中间件。
#[router(
    routes [
    ("/adm/auth/login", post(login)),
    ("/adm/auth/logout", post(logout)),
    ("/adm/auth/public-key", get(public_key)),
    ("/adm/auth/me", get(me)),
    ("/adm/auth/change-password", post(change_password)),
    ("/adm/auth/change-audit-password", post(change_audit_password)),
    ("/adm/auth/change-pay-password", post(change_pay_password)),
    ("/adm/auth/verify-password", post(verify_password)),
    ("/adm/auth/verify-audit-password", post(verify_audit_password)),
    ]
)]
struct AdmAuthRouter;
