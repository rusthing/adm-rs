//! # 业务接口鉴权
//!
//! **验签只在 gatex 做。** adm 只读网关验签后注入的 `X-User-Id`；
//! 没有令牌的服务内网调用直传这一个头即可。会话 ID（`jti`）不进请求头——
//! 需要撤销会话的地方自己验令牌取。
//!
//! ## 信任边界
//!
//! 安全边界是 K8s 网络，不是应用层。网关注入前会无条件剥离客户端自带的
//! 同名头，所以经过网关的请求里它是可信的。`auth.dev-bypass` 只在
//! dev 环境开启，供不经过网关的本地测试使用；此时当前用户固定为系统账号 0。
//!
//! ## 失败响应
//!
//! 缺 `X-User-Id` 返回 HTTP 401 + `Ro.code = ADM00005`。
//!
//! ## 身份认证 + 接口级授权（authz）
//!
//! 本中间件证明「请求来自哪个用户」，再按 `authz` 模式决定要不要按权限 URN 拒绝：
//!
//! | `[auth] authz` | 行为 |
//! |---|---|
//! | `off`（默认） | 不判，与此前完全一致 |
//! | `audit` | 接口受控而用户没有该权限点 → 记一条 `warn` 放行 |
//! | `enforce` | 同上 → HTTP 403 + `ADM00011` |
//!
//! 判定规则见 [`crate::svc::adm_authz`]：URN = `METHOD` + `MatchedPath`，
//! 不在权限点总表里的路径（登录、`/me`）不受控。`dev-bypass` 下用户是系统账号，
//! 不判授权。
//!
//! 校验通过后调用 [`crate::svc::load_scope_ctx`] 计算角色可见范围，
//! 并用 [`crate::svc::with_scope`] 包住下游 handler，使 `#[dao]` 层强制过滤生效。

use crate::config::{AuthzMode, authz_mode};
use crate::cst::{ADM_CODE_FORBIDDEN, ADM_CODE_TOKEN_INVALID};
use crate::svc::{
    AdmScopeCtx, AuthzDecision, decide, load_perm_ids, load_scope_ctx, request_urn,
    subject_allowed_for_org_scoped, with_scope,
};
use crate::utils::perm_registry;
use axum::extract::{MatchedPath, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use robotech::api::Ro;

/// 控制器读取的当前用户头名
pub const USER_ID_HEADER_NAME: &str = "X-User-Id";

/// 网关注入的会话头名（= 令牌里的 `jti`，即 `adm_login_log.id`）
///
/// 只用于操作审计记录「这条操作属于哪次登录」。它不是凭证：adm 不做任何
/// 鉴权判断依赖它，缺了只是审计少一列。
pub const SESSION_ID_HEADER_NAME: &str = "X-Session-Id";

/// # 从请求头取当前会话 ID
///
/// 网关验签后注入；内网直连、`dev-bypass`、免登录路由都没有这个头，返回 `None`。
/// 取不到不影响业务，因此非法值也按 `None` 处理，不返回 401。
pub fn current_session_id(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(SESSION_ID_HEADER_NAME)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
}

/// # 从请求头取当前用户 ID
///
/// 这个值由 gatex 验签后注入；dev-bypass 时固定为 0。
pub fn current_user_id(headers: &HeaderMap) -> Result<u64, String> {
    let raw = headers
        .get(USER_ID_HEADER_NAME)
        .ok_or_else(|| "缺少 X-User-Id 请求头".to_string())?
        .to_str()
        .map_err(|e| format!("X-User-Id 不是合法 UTF-8: {e}"))?;
    raw.parse::<u64>()
        .map_err(|_| format!("X-User-Id 格式不正确: {raw}"))
}

/// # 业务接口鉴权中间件
pub async fn require_auth(mut request: Request, next: Next) -> Response {
    if crate::config::dev_bypass_enabled() {
        return dev_bypass(request, next).await;
    }

    let user_id = match current_user_id(request.headers()) {
        Ok(user_id) => user_id,
        Err(error) => return unauthorized(&error),
    };

    // 网关已经注入过，这里再写一次是为了覆盖任何客户端自带的值（内网直连时）。
    let Ok(value) = HeaderValue::from_str(&user_id.to_string()) else {
        return unauthorized("X-User-Id 格式不正确");
    };
    request.headers_mut().insert(USER_ID_HEADER_NAME, value);

    // 数据范围在中间件里算一次，包进 task_local；之后所有 #[dao] 生成的
    // 读写方法都会自动叠加同一套条件。查库失败不能放行，否则等于整片越权。
    let ctx = match load_scope_ctx(user_id).await {
        Ok(ctx) => ctx,
        Err(error) => {
            tracing::error!("[adm] 计算角色可见范围失败: {error}");
            return scope_error(&error.to_string());
        }
    };

    let mode = authz_mode();
    // 只有组织级角色绑定的用户是「组织内管理员」：全局配置类接口一律拒绝，
    // 与 authz 模式无关，否则 authz=off 时等于可以给自己加全局绑定或改角色权限。
    if ctx.org_scoped_only {
        let matched = request.extensions().get::<MatchedPath>().cloned();
        if let Some(matched) = matched {
            let urn = request_urn(request.method(), matched.as_str());
            if let Some(response) = deny_global_config_for_org_scoped(&urn, &ctx) {
                return response;
            }
        }
    }
    if mode != AuthzMode::Off {
        // `&Request` 不是 Send（axum 的 Body 不 Sync），跨 await 不能借它；
        // 先把要用的两样取出来
        let matched = request.extensions().get::<MatchedPath>().cloned();
        let urn = matched.map(|matched| request_urn(request.method(), matched.as_str()));
        if let Some(response) = authorize(urn, &ctx, mode).await {
            return response;
        }
    }
    let audit_urn = request
        .extensions()
        .get::<MatchedPath>()
        .cloned()
        .map(|matched| request_urn(request.method(), matched.as_str()));
    let audit_write = crate::web::op_log_audit::should_audit(request.method());
    let audit_session = current_session_id(request.headers());
    let response = with_scope(ctx, next.run(request)).await;
    if audit_write {
        crate::web::op_log_audit::audit_response(user_id, audit_session, audit_urn, response).await
    } else {
        response
    }
}

/// # 开发环境免登录
async fn dev_bypass(mut request: Request, next: Next) -> Response {
    request
        .headers_mut()
        .insert(USER_ID_HEADER_NAME, HeaderValue::from_static("0"));

    let ctx = match load_scope_ctx(0).await {
        Ok(ctx) => ctx,
        Err(error) => {
            tracing::error!("[adm] 计算系统账号可见范围失败: {error}");
            return scope_error(&error.to_string());
        }
    };
    with_scope(ctx, next.run(request)).await
}

/// 统一 401 响应
fn unauthorized(detail: &str) -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(
            Ro::<()>::warn("未登录或令牌已失效".to_string())
                .code(Some(ADM_CODE_TOKEN_INVALID.to_string()))
                .detail(Some(detail.to_string())),
        ),
    )
        .into_response()
}

/// # 组织级绑定访问全局配置接口：直接拒绝
///
/// 只有组织级绑定的用户没有任何全局绑定，角色 / 权限 / 菜单 / 应用 / 日志等全局配置
/// 接口与组织范围无关，放行等于可以给自己加全局绑定或改角色权限，因此无论 authz
/// 模式都直接拒绝。不受控接口（登录、`/me` 等）与组织数据类主体不在此列。
fn deny_global_config_for_org_scoped(urn: &str, ctx: &AdmScopeCtx) -> Option<Response> {
    let Some(registry) = perm_registry() else {
        tracing::error!("[adm] 权限点总表尚未装配，组织级绑定请求 {urn} 拒绝");
        return Some(forbidden(urn, "访问全局配置"));
    };
    let Some(perm_id) = registry.by_urn(urn) else {
        return None;
    };
    let Some(perm) = registry.by_id(perm_id) else {
        return None;
    };
    if subject_allowed_for_org_scoped(&perm.subject) {
        return None;
    }
    let action = perm.action_label();
    tracing::warn!(
        target: "adm::authz",
        user_id = ctx.user_id,
        urn = %urn,
        perm_id = perm.id,
        perm = %perm.name,
        action = %action,
        "组织级角色绑定不能访问全局配置接口，已拒绝"
    );
    Some(forbidden(urn, &action))
}

/// # 接口级授权：受控接口但没有权限点时，按模式记日志或拒绝
///
/// 返回 `Some(响应)` 表示请求到此为止（拒绝，或判定本身出错）。
async fn authorize(urn: Option<String>, ctx: &AdmScopeCtx, mode: AuthzMode) -> Option<Response> {
    // 没有匹配到路由的请求交给 404；授权只对真实接口有意义
    let urn = urn?;
    // 装配阶段已保证 authz 非 off 时总表非空；真缺了就拒绝，不能退化成全放行
    let Some(registry) = perm_registry() else {
        tracing::error!("[adm] authz 已开启但权限点总表尚未装配，拒绝请求");
        return Some(authz_error());
    };

    let user_perm_ids = match load_perm_ids(&registry, &ctx.role_ids).await {
        Ok(ids) => ids,
        Err(error) => {
            tracing::error!("[adm] 加载用户权限失败，拒绝请求: {error}");
            return Some(authz_error());
        }
    };

    let AuthzDecision::Denied(perm) = decide(&registry, &user_perm_ids, &urn) else {
        return None;
    };
    let action = perm.action_label();
    match mode {
        AuthzMode::Audit => {
            tracing::warn!(
                target: "adm::authz",
                user_id = ctx.user_id,
                urn = %urn,
                perm_id = perm.id,
                perm = %perm.name,
                action = %action,
                "authz audit：用户没有{}的权限，已放行",
                action
            );
            None
        }
        AuthzMode::Enforce => {
            tracing::warn!(
                target: "adm::authz",
                user_id = ctx.user_id,
                urn = %urn,
                perm_id = perm.id,
                perm = %perm.name,
                action = %action,
                "authz 拒绝：用户没有{}的权限",
                action
            );
            Some(forbidden(&urn, &action))
        }
        AuthzMode::Off => None,
    }
}

/// 无权限：HTTP 403 + `ADM00011`
fn forbidden(urn: &str, action: &str) -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(
            Ro::<()>::warn("没有该操作的权限".to_string())
                .code(Some(ADM_CODE_FORBIDDEN.to_string()))
                .detail(Some(format!("缺少权限点 {urn}（{action}）"))),
        ),
    )
        .into_response()
}

/// 授权判定本身出错：返回 500，不放行
fn authz_error() -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(Ro::<()>::warn("权限校验失败".to_string()).detail(Some("请稍后重试".to_string()))),
    )
        .into_response()
}

/// 数据范围计算失败：返回 500，不放行任何业务查询
fn scope_error(detail: &str) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(
            Ro::<()>::warn("数据范围计算失败".to_string())
                .detail(Some(detail.to_string())),
        ),
    )
        .into_response()
}

/// # 变更后重写权限快照
///
/// 挂在 CRUD 路由外层：请求成功且落在权限/角色相关路径时，在响应后异步把新
/// 快照写入 Redis 并发布变更通知。失败只告警，网关保留旧快照，下一次变更重写。
pub async fn notify_authz_changes(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let response = next.run(request).await;
    if response.status().is_success() && is_mutation_method(&method) && is_authz_path(&path) {
        crate::utils::publish_authz_snapshot("权限/角色变更");
    }
    response
}

fn is_mutation_method(method: &axum::http::Method) -> bool {
    matches!(
        *method,
        axum::http::Method::POST
            | axum::http::Method::PUT
            | axum::http::Method::PATCH
            | axum::http::Method::DELETE
    )
}

/// 权限/角色相关路径的前缀；路由清单由 report 自己触发推送。
fn is_authz_path(path: &str) -> bool {
    ["/adm/perm", "/adm/role"]
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 只有写请求才触发推送() {
        assert!(is_mutation_method(&axum::http::Method::POST));
        assert!(is_mutation_method(&axum::http::Method::PUT));
        assert!(is_mutation_method(&axum::http::Method::DELETE));
        assert!(!is_mutation_method(&axum::http::Method::GET));
    }

    #[test]
    fn 只看权限与角色路径() {
        assert!(is_authz_path("/adm/perm"));
        assert!(is_authz_path("/adm/perm/123"));
        assert!(is_authz_path("/adm/role-perm/save"));
        assert!(is_authz_path("/adm/role-user/1"));
        assert!(!is_authz_path("/adm/menu"));
        assert!(!is_authz_path("/adm/user"));
    }

    fn headers_with(name: &'static str, value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(name, HeaderValue::from_str(value).expect("header"));
        headers
    }

    #[test]
    fn parse_user_id() {
        assert_eq!(
            current_user_id(&headers_with(USER_ID_HEADER_NAME, "10086")),
            Ok(10086)
        );
    }

    #[test]
    fn reject_bad_shapes() {
        assert!(current_user_id(&HeaderMap::new()).is_err());
        assert!(current_user_id(&headers_with(USER_ID_HEADER_NAME, "abc")).is_err());
        assert!(current_user_id(&headers_with(USER_ID_HEADER_NAME, "-1")).is_err());
    }

    /// 接口级授权的前提：`Router::layer(from_fn(..))` 里的中间件能拿到**路由模板**
    /// （`/adm/org/{id}` 而不是 `/adm/org/123`），否则 URN 对不上权限点。
    /// 没匹配到路由的请求没有它，授权必须放行交给 404。
    #[tokio::test]
    async fn matched_path_is_the_route_template_inside_the_layer() {
        use axum::Router;
        use axum::body::{Body, to_bytes};
        use axum::middleware::from_fn;
        use axum::routing::get;
        use tower::ServiceExt;

        async fn probe(request: Request, next: Next) -> Response {
            // 匹配到路由：把模板原样回出来；没匹配到：交给下游（框架 fallback 给 404）
            let matched = request.extensions().get::<MatchedPath>().cloned();
            match matched {
                Some(path) => (StatusCode::OK, path.as_str().to_string()).into_response(),
                None => next.run(request).await,
            }
        }

        let app = Router::new()
            .route("/adm/org/{id}", get(|| async { "ok" }))
            .layer(from_fn(probe))
            .with_state(());

        let matched = app.clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri("/adm/org/123")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let body = to_bytes(matched.into_body(), 1024).await.expect("body");
        assert_eq!(body, "/adm/org/{id}");

        let unmatched = app.clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri("/adm/nope/123")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(unmatched.status(), StatusCode::NOT_FOUND);
    }
}

