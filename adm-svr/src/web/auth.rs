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
//! ## 只做身份认证，不做接口级授权
//!
//! 本中间件只证明「请求来自哪个用户」，不按权限 URN 拒绝请求。
//! 校验通过后调用 [`crate::svc::load_scope_ctx`] 计算角色可见范围，
//! 并用 [`crate::svc::with_scope`] 包住下游 handler，使 `#[dao]` 层强制过滤生效。

use crate::cst::ADM_CODE_TOKEN_INVALID;
use crate::svc::{load_scope_ctx, with_scope};
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use robotech::api::Ro;

/// 控制器读取的当前用户头名
pub const USER_ID_HEADER_NAME: &str = "X-User-Id";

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
    with_scope(ctx, next.run(request)).await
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
