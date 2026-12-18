//! # 认证控制器
//!
//! 登录 / 登出两个接口。这里**不用** `#[ctrl]` 宏：那个宏生成的是「一张表一套
//! CRUD」的 21 个方法，认证不属于任何一张表。手写两个处理器，路由与接口文档
//! 仍走 `#[router]` / `#[api_doc]`，和其它实体保持一样的注册方式。
//!
//! ## 客户端 IP
//!
//! 优先取网关写入的 `X-Real-IP`：gatex 只有在 TCP 对端命中
//! `[forwarded] trusted-proxies` 时才解析 nginx / Apache / SLB 等代理头，
//! 并覆盖客户端伪造的同名头，所以经过网关时这里是还原后的真实来源。
//!
//! 没有这个头（本地直连调试）或值不是合法 IP 时，回退到连进来的
//! `SocketAddr`（服务端用 `into_make_service_with_connect_info` 启动）。
//! adm 自己**不直接解析** `X-Forwarded-For` / `Forwarded`：那些头客户端
//! 也能写，信任边界应由网关的可信代理白名单统一判定。

use crate::cst::ADM_CODE_TOKEN_INVALID;
use crate::dto::{
    AdmChangeAuxPasswordDto, AdmChangePasswordDto, AdmLoginDto, AdmVerifyAuditPasswordDto,
    AdmVerifyPasswordDto,
};
use crate::svc::AdmAuthSvc;
use crate::vo::{AdmLoginVo, AdmLogoutVo, AdmMeVo, AdmPublicKeyVo, AdmVerifyAuditPasswordVo};
use crate::utils::{
    AUTH_COOKIE_NAME, auth_cookie, clear_auth_cookie, key_source, public_key_pem, token_jti,
};
use crate::web::auth::current_user_id;
use axum::debug_handler;
use axum::extract::ConnectInfo;
use axum::http::HeaderMap;
use axum::http::header::SET_COOKIE;
use axum::response::{IntoResponse, Json};
use robotech::api::Ro;
use robotech::web::CtrlError;
use std::net::SocketAddr;
use wheel_rs::time_utils::now_ms;

/// # 登录
///
/// 校验账号与口令，成功后签发令牌。业务失败（口令错、已锁定、已停用）
/// 返回 HTTP 200 + `Ro.code`，见 [`crate::cst`]。
///
/// ## 请求头
/// 无（这是唯一不需要 `X-User-Id` 的写接口）
///
/// ## 请求体
/// * `AdmLoginDto` - 账号标识 + 前端一次摘要
///
/// ## 返回值
/// * `Ro<AdmLoginVo>` - 令牌、到期时间、是否仍是初始口令
#[utoipa::path(
    post,
    path = "/adm/auth/login",
    request_body = AdmLoginDto,
    responses((status = OK, body = Ro<AdmLoginVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn login(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    payload: Result<Json<AdmLoginDto>, axum::extract::rejection::JsonRejection>,
) -> Result<impl IntoResponse, CtrlError> {
    let login_ip = request_client_ip(&headers, addr);
    let Json(dto) = match payload {
        Ok(payload) => payload,
        Err(rejection) => {
            crate::svc::AdmLoginFailLogSvc::record_best_effort(crate::svc::LoginFailRecord {
                user_id: None,
                account: "",
                reason: "invalid_json",
                detail: Some(rejection.body_text()),
                login_ip: &login_ip,
                login_ms: now_ms() as i64,
            })
            .await;
            // 保持 Axum 原有的 JSON 提取错误响应，不把拒绝类型包装成 CtrlError。
            return Ok(rejection.into_response());
        }
    };
    let ro = AdmAuthSvc::login(dto, &login_ip).await?;
    let mut headers = HeaderMap::new();
    // Web 六端靠这个 HttpOnly Cookie 免拼头；JSON 里的 token 仍保留给
    // Unity / 移动 App 走 Bearer。登录失败绝不下发 Cookie（否则会踢掉旧会话）。
    if ro.is_ok()
        && let Some(vo) = ro.extra.as_ref()
    {
        let max_age = vo.expire_ms.saturating_sub(now_ms()) / 1000;
        if let Ok(value) = axum::http::HeaderValue::from_str(&auth_cookie(&vo.token, max_age)) {
            headers.insert(SET_COOKIE, value);
        }
    }
    Ok((headers, Json(ro)).into_response())
}

/// # 登出
///
/// 会话立即作废（删 Redis 会话键）并回写本次会话的登出时间。
///
/// 会话 ID（`jti`）**只从请求里的令牌取**：用本地密钥验签后读 `jti`。
/// 网关注入的 `X-Session-Id` 只用于操作审计，不能拿来踢人——请求头是调用方
/// 能塞的东西，信它就等于谁都能把别人的会话下线。
///
/// 这条路由在网关侧是**免认证**的：令牌可能已经过期、Redis 键可能已经随 TTL
/// 消失，但「清掉浏览器 Cookie」这一步不能因为 401 做不了。所以顺序是——先无条件
/// 清 Cookie，再尽力删会话；删不掉也不影响浏览器退出登录。
///
/// ## 请求头
/// * `Authorization` / `Cookie` - 令牌，用于反推会话 ID（可省略）
///
/// ## 返回值
/// * `Ro<AdmLogoutVo>` - 登出时间；拿不到会话 ID 时 `Ro.code` 为
///   [`ADM_CODE_TOKEN_INVALID`]，HTTP 仍是 200（Cookie 一定被清掉）
#[utoipa::path(
    post,
    path = "/adm/auth/logout",
    responses((status = OK, body = Ro<AdmLogoutVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn logout(headers: HeaderMap) -> Result<impl IntoResponse, CtrlError> {
    // 不管令牌对不对都先清 Cookie：浏览器侧必须能退出，哪怕这次没撤销成 Redis 键。
    let mut response_headers = HeaderMap::new();
    if let Ok(value) = axum::http::HeaderValue::from_str(&clear_auth_cookie()) {
        response_headers.insert(SET_COOKIE, value);
    }

    let jti = request_token(&headers).and_then(|token| token_jti(&token));
    let body = match jti {
        Some(jti) => AdmAuthSvc::logout(jti).await?,
        None => Ro::warn("没有可用的会话凭证，Cookie 已清除".to_string())
            .code(Some(ADM_CODE_TOKEN_INVALID.to_string())),
    };
    Ok((response_headers, Json(body)))
}

/// # 当前验签公钥
///
/// 网关只拿公钥，私钥不出 adm。密钥是自动生成的时候，这是唯一的获取途径：
/// 把返回值里的 `publicKey` 整段贴到 uiam 网关表单的「验签公钥」即可。
///
/// 不需要认证：公钥本来就是公开信息，而且这个接口要在登录之前就能调
/// （否则新部署环境没法自举）。
///
/// ## 返回值
/// * `Ro<AdmPublicKeyVo>` - 公钥 PEM 与私钥来源
/// * `Ro.code` 非 0 - 密钥尚未就绪（解析失败），见服务日志
#[utoipa::path(
    get,
    path = "/adm/auth/public-key",
    responses((status = OK, body = Ro<AdmPublicKeyVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn public_key() -> Json<Ro<AdmPublicKeyVo>> {
    match public_key_pem() {
        Some(public_key) => Json(
            Ro::success("ok".to_string()).extra(Some(AdmPublicKeyVo {
                public_key,
                algorithm: "ES512".to_string(),
                source: key_source(),
            })),
        ),
        None => Json(Ro::warn("签名密钥尚未就绪，请看服务日志".to_string())),
    }
}

/// 登录审计使用的客户端 IP：优先网关还原并覆盖写入的 `X-Real-IP`，
/// 缺失或不是合法 IP 时回退到 TCP 对端地址。
///
/// 只接受单个 `IpAddr`，不接受 `1.2.3.4:5678`、逗号拼接的代理链或域名：
/// 审计字段应当是一个确定的地址，解析不了就退回连接地址。
fn request_client_ip(headers: &HeaderMap, peer: SocketAddr) -> String {
    headers
        .get("x-real-ip")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|value| value.parse::<std::net::IpAddr>().ok())
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| peer.ip().to_string())
}

#[cfg(test)]
mod client_ip_tests {
    use super::request_client_ip;
    use axum::http::{HeaderMap, HeaderValue};
    use std::net::SocketAddr;

    fn peer() -> SocketAddr {
        "10.0.0.9:54321".parse().unwrap()
    }

    #[test]
    fn 优先使用网关写入的真实_ip() {
        let mut headers = HeaderMap::new();
        headers.insert("x-real-ip", HeaderValue::from_static("203.0.113.8"));
        assert_eq!(request_client_ip(&headers, peer()), "203.0.113.8");
    }

    #[test]
    fn 缺失或非法时回退连接地址() {
        let mut headers = HeaderMap::new();
        assert_eq!(request_client_ip(&headers, peer()), "10.0.0.9");

        for invalid in ["not-an-ip", "1.2.3.4:5678", "1.2.3.4, 10.0.0.1"] {
            headers.insert("x-real-ip", HeaderValue::from_str(invalid).unwrap());
            assert_eq!(
                request_client_ip(&headers, peer()),
                "10.0.0.9",
                "非法值 {invalid} 不能写进审计字段"
            );
        }
    }

    #[test]
    fn 接受ipv6并规范化() {
        let mut headers = HeaderMap::new();
        headers.insert("x-real-ip", HeaderValue::from_static("2001:db8::1234"));
        assert_eq!(request_client_ip(&headers, peer()), "2001:db8::1234");
    }
}

/// 从请求里取令牌：Bearer 优先，其次 adm 自己的会话 Cookie
fn request_token(headers: &HeaderMap) -> Option<String> {
    let bearer = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|raw| raw.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token.trim().to_string())
        .filter(|token| !token.is_empty());
    if bearer.is_some() {
        return bearer;
    }

    headers
        .get(axum::http::header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|raw| {
            raw.split(';').find_map(|pair| {
                let (name, value) = pair.trim().split_once('=')?;
                (name == AUTH_COOKIE_NAME && !value.is_empty()).then(|| value.to_string())
            })
        })
}

/// # 当前用户聚合信息
///
/// 返回当前令牌对应账号的资料、角色、权限与可见菜单。前端登录后调用它完成
/// 侧栏渲染与按钮级鉴权，不再依赖 `id=1 / name=admin` 之类的超管启发式。
///
/// ## 请求头
/// * `Authorization` - `Bearer <登录拿到的令牌>`
///
/// ## 返回值
/// * `Ro<AdmMeVo>` - 聚合结果
/// * `ADM00005` - 缺少令牌 / 令牌无效 / 已登出 / 已过期
#[utoipa::path(
    get,
    path = "/adm/auth/me",
    params(("Authorization" = String, Header, description = "Bearer <token>")),
    responses((status = OK, body = Ro<AdmMeVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn me(headers: HeaderMap) -> Result<Json<Ro<AdmMeVo>>, CtrlError> {
    // dev-bypass：前端不带令牌，直接按系统账号 0 返回菜单与权限。
    if crate::config::dev_bypass_enabled() {
        return Ok(Json(AdmAuthSvc::me(0).await?));
    }
    match current_user_id(&headers) {
        Ok(user_id) => Ok(Json(AdmAuthSvc::me(user_id).await?)),
        Err(detail) => Ok(Json(
            Ro::warn("未登录或令牌已失效".to_string())
                .code(Some(ADM_CODE_TOKEN_INVALID.to_string()))
                .detail(Some(detail)),
        )),
    }
}

/// # 修改当前用户登录口令
///
/// 个人中心专用接口：只改自己的登录口令，必须带旧口令。
/// 两个字段都是前端算好的一次摘要 `SM3(明文)`，与登录口令的既有约定一致。
///
/// ## 请求头
/// * `Authorization` - `Bearer <登录拿到的令牌>`
///
/// ## 请求体
/// * `AdmChangePasswordDto` - `oldPswd` / `newPswd`
///
/// ## 返回值
/// * `Ro<()>` - 修改成功
/// * `ADM00001` - 旧口令不正确
/// * `ADM00005` - 令牌无效
#[utoipa::path(
    post,
    path = "/adm/auth/change-password",
    request_body = AdmChangePasswordDto,
    params(("Authorization" = String, Header, description = "Bearer <token>")),
    responses((status = OK, description = "口令修改成功"))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn change_password(
    headers: HeaderMap,
    Json(dto): Json<AdmChangePasswordDto>,
) -> Result<Json<Ro<()>>, CtrlError> {
    match current_user_id(&headers) {
        Ok(user_id) => Ok(Json(AdmAuthSvc::change_password(user_id, dto).await?)),
        Err(detail) => Ok(Json(
            Ro::warn("未登录或令牌已失效".to_string())
                .code(Some(ADM_CODE_TOKEN_INVALID.to_string()))
                .detail(Some(detail)),
        )),
    }
}

/// # 修改当前用户审核口令
///
/// 个人中心自助接口：用**登录口令**确认是本人，再设置 / 清空审核口令。
/// 审核口令只用于高危操作的二次确认，改了不影响登录，也不吊销会话。
///
/// ## 请求体
/// * `AdmChangeAuxPasswordDto` - `loginPswd`（登录口令的 `SM3(明文)`）、
///   `newPswd`（新审核口令的 `SM3(明文)`；为空表示清空）
///
/// ## 返回值
/// * `Ro<()>` - 修改成功
/// * `ADM00001` - 登录口令不正确
/// * `ADM00005` - 令牌无效
#[utoipa::path(
    post,
    path = "/adm/auth/change-audit-password",
    request_body = AdmChangeAuxPasswordDto,
    params(("Authorization" = String, Header, description = "Bearer <token>")),
    responses((status = OK, description = "审核口令修改成功"))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn change_audit_password(
    headers: HeaderMap,
    Json(dto): Json<AdmChangeAuxPasswordDto>,
) -> Result<Json<Ro<()>>, CtrlError> {
    match current_user_id(&headers) {
        Ok(user_id) => Ok(Json(AdmAuthSvc::change_audit_password(user_id, dto).await?)),
        Err(detail) => Ok(Json(
            Ro::warn("未登录或令牌已失效".to_string())
                .code(Some(ADM_CODE_TOKEN_INVALID.to_string()))
                .detail(Some(detail)),
        )),
    }
}

/// # 修改当前用户支付口令
///
/// 与审核口令同一条实现：验证登录口令后写 `pay_pswd`，为空表示清空
/// （支付口令没有回退规则，清空即「未设置」）。
#[utoipa::path(
    post,
    path = "/adm/auth/change-pay-password",
    request_body = AdmChangeAuxPasswordDto,
    params(("Authorization" = String, Header, description = "Bearer <token>")),
    responses((status = OK, description = "支付口令修改成功"))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn change_pay_password(
    headers: HeaderMap,
    Json(dto): Json<AdmChangeAuxPasswordDto>,
) -> Result<Json<Ro<()>>, CtrlError> {
    match current_user_id(&headers) {
        Ok(user_id) => Ok(Json(AdmAuthSvc::change_pay_password(user_id, dto).await?)),
        Err(detail) => Ok(Json(
            Ro::warn("未登录或令牌已失效".to_string())
                .code(Some(ADM_CODE_TOKEN_INVALID.to_string()))
                .detail(Some(detail)),
        )),
    }
}

/// # 校验当前用户口令（高危操作二次确认）
///
/// 供其它服务在删除、发布、改权限等高风险动作前确认操作人身份。身份取
/// `Authorization: Bearer` 里的当前用户，请求体只带口令的一次摘要；
/// **不累加登录失败次数、不触发账号锁定、不创建会话、不刷新令牌**。
///
/// ## 请求头
/// * `Authorization` - `Bearer <登录拿到的令牌>`
///
/// ## 请求体
/// * `AdmVerifyPasswordDto` - `loginPswd`（`SM3(明文)`，64 位十六进制）
///
/// ## 返回值
/// * `Ro<()>` - 口令正确
/// * `ADM00005` - 令牌无效
/// * `ADM00007` - 口令不正确
/// * `ADM00008` - 错误尝试过于频繁
/// * `ADM00009` - 当前用户不可用（不存在 / 停用 / 锁定 / 过期）
#[utoipa::path(
    post,
    path = "/adm/auth/verify-password",
    request_body = AdmVerifyPasswordDto,
    params(("Authorization" = String, Header, description = "Bearer <token>")),
    responses((status = OK, description = "口令校验通过"))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn verify_password(
    headers: HeaderMap,
    Json(dto): Json<AdmVerifyPasswordDto>,
) -> Result<Json<Ro<()>>, CtrlError> {
    match current_user_id(&headers) {
        Ok(user_id) => Ok(Json(AdmAuthSvc::verify_password(user_id, dto).await?)),
        Err(detail) => Ok(Json(
            Ro::warn("未登录或令牌已失效".to_string())
                .code(Some(ADM_CODE_TOKEN_INVALID.to_string()))
                .detail(Some(detail)),
        )),
    }
}

/// # 校验当前用户审核口令（高危操作二次确认）
///
/// 与 `/adm/auth/verify-password` 同一套鉴权、频控与审计，但优先比对用户表中
/// 独立的审核口令 `audit_pswd`。删除画布节点等需要「审核」语义的动作应调用这里。
///
/// 审核口令为空时**由服务端回退校验登录口令** `login_pswd`：请求体仍然只有
/// 一个口令字段，调用方不需要也不应该在客户端决定送哪一份；本次实际比对了
/// 哪一种口令通过响应里的 `pswdKind` 告知，仅供提示文案使用。
///
/// ## 请求头
/// * `Authorization` - `Bearer <登录拿到的令牌>`
///
/// ## 请求体
/// * `AdmVerifyAuditPasswordDto` - `auditPswd`（`SM3(明文)`，64 位十六进制）
///
/// ## 返回值
/// * `Ro<AdmVerifyAuditPasswordVo>` - 口令正确，`pswdKind` 说明实际校验类型
/// * `ADM00005` - 令牌无效
/// * `ADM00007` - 口令不正确
/// * `ADM00008` - 错误尝试过于频繁
/// * `ADM00009` - 当前用户不可用（不存在 / 停用 / 锁定 / 过期）
///
/// `ADM00010`（未设置审核口令）**不再返回**：该情况已改为回退校验登录口令。
#[utoipa::path(
    post,
    path = "/adm/auth/verify-audit-password",
    request_body = AdmVerifyAuditPasswordDto,
    params(("Authorization" = String, Header, description = "Bearer <token>")),
    responses((status = OK, body = Ro<AdmVerifyAuditPasswordVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn verify_audit_password(
    headers: HeaderMap,
    Json(dto): Json<AdmVerifyAuditPasswordDto>,
) -> Result<Json<Ro<AdmVerifyAuditPasswordVo>>, CtrlError> {
    match current_user_id(&headers) {
        Ok(user_id) => Ok(Json(AdmAuthSvc::verify_audit_password(user_id, dto).await?)),
        Err(detail) => Ok(Json(
            Ro::warn("未登录或令牌已失效".to_string())
                .code(Some(ADM_CODE_TOKEN_INVALID.to_string()))
                .detail(Some(detail)),
        )),
    }
}
