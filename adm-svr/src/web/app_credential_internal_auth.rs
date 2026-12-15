//! gatex → adm 内部凭证解析接口的 HMAC 认证。
//!
//! 与用户会话完全分离：密钥来自 `APP_CREDENTIAL_SERVICE_KEY`，签名覆盖
//! 时间戳、nonce、方法、路径和请求体 SHA-256。时间窗外的请求与重复 nonce
//! 一律拒绝；该中间件不信任客户端提供的 X-User-Id。

use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_SKEW_SECS: i64 = 60;
// 必须严格大于“过去 60s + 未来 60s”的整个可接受窗口，避免边界时刻
// Redis key 先过期而请求时间戳仍在窗口内，导致同一 nonce 可重放。
const NONCE_TTL_SECS: u64 = 180;
const NONCE_KEY_PREFIX: &str = "adm:app-credential:nonce:";

/// 每个内部端点只接受自己的调用方密钥，避免 uiam 被盗用后直接读取上游秘密。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InternalCaller {
    Gatex,
    Uiam,
}

impl InternalCaller {
    fn key_env(self) -> &'static str {
        match self {
            Self::Gatex => "APP_CREDENTIAL_GATEX_KEY",
            Self::Uiam => "APP_CREDENTIAL_UIAM_KEY",
        }
    }

    fn allowed_paths(self) -> &'static [&'static str] {
        match self {
            Self::Gatex => &["/internal/app-credential/resolve"],
            Self::Uiam => &["/internal/app-credential/validate-bindings"],
        }
    }
}

fn caller_secrets(caller: InternalCaller) -> Result<Vec<String>, Response> {
    let mut secrets = Vec::with_capacity(2);
    if let Some(value) = std::env::var(caller.key_env())
        .ok()
        .filter(|value| !value.trim().is_empty())
    {
        secrets.push(value);
    }
    if let Some(value) = std::env::var("APP_CREDENTIAL_SERVICE_KEY")
        .ok()
        .filter(|value| !value.trim().is_empty())
    {
        // 滚动期同时接受旧共享 key；它不是另一个角色的专用 key。
        // 所有客户端切换并移除该环境变量后，此候选自动消失。
        secrets.push(value);
    }
    if secrets.is_empty() {
        return Err(unauthorized("内部凭证服务认证未配置"));
    }
    Ok(secrets)
}

fn match_secret(secrets: &[String], canonical: &str, provided: &str) -> Option<String> {
    for secret in secrets {
        let Ok(expected) = sign(secret, canonical) else {
            continue;
        };
        if expected.len() == provided.len()
            && bool::from(subtle::ConstantTimeEq::ct_eq(
                expected.as_bytes(),
                provided.as_bytes(),
            ))
        {
            return Some(secret.clone());
        }
    }
    None
}

type HmacSha256 = Hmac<Sha256>;

/// 多 adm 副本共享 Redis 防重放。SET NX 是原子操作；Redis 不可用时拒绝，
/// 不退回进程内缓存，否则重放请求落到另一副本仍可能被接受。
async fn consume_nonce(nonce: &str, secret: &str) -> Result<(), Response> {
    let key_fingerprint = hex::encode(Sha256::digest(secret.as_bytes()));
    let key = format!("{NONCE_KEY_PREFIX}{key_fingerprint}:{nonce}");
    let mut conn =
        robotech::redis::get_redis_conn().map_err(|_| unauthorized("内部请求防重放存储不可用"))?;
    let inserted: Option<String> = redis::cmd("SET")
        .arg(&key)
        .arg("1")
        .arg("EX")
        .arg(NONCE_TTL_SECS)
        .arg("NX")
        .query_async(&mut conn)
        .await
        .map_err(|_| unauthorized("内部请求防重放存储不可用"))?;
    if inserted.is_none() {
        return Err(unauthorized("服务请求 nonce 已使用"));
    }
    Ok(())
}

fn unauthorized(message: &str) -> Response {
    (StatusCode::UNAUTHORIZED, message.to_string()).into_response()
}

fn timestamp_is_fresh(now: i64, timestamp: i64) -> bool {
    // i64::MIN 等极端输入不能在 `now - timestamp` 时溢出并 panic。
    let skew = i128::from(now) - i128::from(timestamp);
    skew.abs() <= i128::from(MAX_SKEW_SECS)
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

fn canonical_message(timestamp: i64, nonce: &str, method: &str, path: &str, body: &[u8]) -> String {
    let body_hash = hex::encode(Sha256::digest(body));
    format!("{timestamp}\n{nonce}\n{method}\n{path}\n{body_hash}")
}

fn sign(secret: &str, canonical: &str) -> Result<String, hmac::digest::InvalidLength> {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())?;
    mac.update(canonical.as_bytes());
    Ok(hex::encode(mac.finalize().into_bytes()))
}

/// axum `from_fn` 中间件要求返回值就是 `Response`，不能直接返回
/// `Result<Response, Response>`；把错误响应原样摊平即可。
pub async fn verify_gatex_request(request: Request, next: Next) -> Response {
    verify_for_caller(InternalCaller::Gatex, request, next).await
}

pub async fn verify_uiam_request(request: Request, next: Next) -> Response {
    verify_for_caller(InternalCaller::Uiam, request, next).await
}

async fn verify_for_caller(caller: InternalCaller, request: Request, next: Next) -> Response {
    match verify_service_request_inner(caller, request, next).await {
        Ok(response) => response,
        Err(response) => response,
    }
}

async fn verify_service_request_inner(
    caller: InternalCaller,
    request: Request,
    next: Next,
) -> Result<Response, Response> {
    let path = request.uri().path();
    if !caller.allowed_paths().contains(&path) {
        return Err(unauthorized("内部调用方无权访问该端点"));
    }
    let secrets = caller_secrets(caller)?;
    let timestamp = header(request.headers(), "x-credential-timestamp")
        .and_then(|v| v.parse::<i64>().ok())
        .ok_or_else(|| unauthorized("缺少有效的服务时间戳"))?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| unauthorized("系统时钟异常"))?
        .as_secs() as i64;
    if !timestamp_is_fresh(now, timestamp) {
        return Err(unauthorized("服务请求时间戳超出允许窗口"));
    }
    let nonce = header(request.headers(), "x-credential-nonce")
        .filter(|v| (8..=128).contains(&v.len()))
        .ok_or_else(|| unauthorized("缺少有效的服务 nonce"))?
        .to_string();
    let signature = header(request.headers(), "x-credential-signature")
        .ok_or_else(|| unauthorized("缺少服务签名"))?
        .to_string();

    let (parts, body) = request.into_parts();
    let bytes = axum::body::to_bytes(body, 64 * 1024)
        .await
        .map_err(|_| unauthorized("无法读取内部请求体"))?;
    let method = parts.method.as_str();
    let path = parts.uri.path();
    let canonical = canonical_message(timestamp, &nonce, method, path, &bytes);
    let authenticated_secret = match_secret(&secrets, &canonical, &signature)
        .ok_or_else(|| unauthorized("服务签名无效"))?;

    consume_nonce(&nonce, &authenticated_secret).await?;

    let request = Request::from_parts(parts, Body::from(bytes));
    Ok(next.run(request).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    static ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[test]
    fn signature_covers_body_and_path() {
        let canonical = canonical_message(100, "nonce-123", "POST", "/internal/test", b"{}");
        let signature = sign("secret", &canonical).unwrap();
        assert_eq!(signature.len(), 64);
        let changed_path = canonical_message(100, "nonce-123", "POST", "/internal/other", b"{}");
        let changed_body = canonical_message(100, "nonce-123", "POST", "/internal/test", b"{ }");
        assert_ne!(signature, sign("secret", &changed_path).unwrap());
        assert_ne!(signature, sign("secret", &changed_body).unwrap());
        assert_ne!(signature, sign("other", &canonical).unwrap());
    }

    #[test]
    fn timestamp_window_is_safe_at_extreme_values_and_boundaries() {
        assert!(timestamp_is_fresh(1_700_000_000, 1_700_000_000));
        assert!(timestamp_is_fresh(1_700_000_000, 1_699_999_940));
        assert!(!timestamp_is_fresh(1_700_000_000, 1_699_999_939));
        assert!(!timestamp_is_fresh(1_700_000_000, i64::MIN));
        assert!(!timestamp_is_fresh(1_700_000_000, i64::MAX));
        assert!(!timestamp_is_fresh(i64::MIN, i64::MAX));
        assert_eq!(NONCE_TTL_SECS, 180);
    }

    #[tokio::test]
    async fn http_signature_window_and_replay_are_enforced_with_real_redis() {
        use axum::Router;
        use axum::middleware::from_fn;
        use axum::routing::post;
        use robotech::redis::{RedisConfig, setup_redis_conn};
        use tower::ServiceExt;

        let secret = "local-hmac-test-key-not-a-production-secret";
        let redis_url = std::env::var("ADM_TEST_REDIS_URL")
            .unwrap_or_else(|_| "redis://127.0.0.1:6379/0".to_string());
        // 测试二进制内可能有其它并行用例；用独立锁避免环境变量互相覆盖。
        let _env_guard = ENV_LOCK.lock().await;
        let previous = std::env::var("APP_CREDENTIAL_GATEX_KEY").ok();
        unsafe { std::env::set_var("APP_CREDENTIAL_GATEX_KEY", secret) };
        unsafe { std::env::remove_var("APP_CREDENTIAL_SERVICE_KEY") };
        let redis_ready = setup_redis_conn(
            RedisConfig {
                url: redis_url.clone(),
            },
            &None,
        )
        .await;
        let redis_available = match robotech::redis::get_redis_conn() {
            Ok(mut conn) => redis::cmd("PING")
                .query_async::<String>(&mut conn)
                .await
                .is_ok(),
            Err(_) => false,
        };
        if redis_ready.is_err() || !redis_available {
            if let Some(value) = previous {
                unsafe { std::env::set_var("APP_CREDENTIAL_GATEX_KEY", value) };
            } else {
                unsafe { std::env::remove_var("APP_CREDENTIAL_GATEX_KEY") };
            }
            eprintln!("跳过 HMAC HTTP 测试：ADM_TEST_REDIS_URL 不可用或需要认证");
            return;
        }

        let app = Router::new()
            .route(
                "/internal/app-credential/resolve",
                post(|| async { StatusCode::NO_CONTENT }),
            )
            .layer(from_fn(verify_gatex_request));
        let body = br#"{"appCode":"demo","userId":1001}"#;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let unique = format!("{}-{}", std::process::id(), now);
        let mut nonces = Vec::new();

        async fn send(app: Router, timestamp: i64, nonce: &str, sign_secret: &str) -> StatusCode {
            let canonical = canonical_message(
                timestamp,
                nonce,
                "POST",
                "/internal/app-credential/resolve",
                BODY,
            );
            let signature = sign(sign_secret, &canonical).unwrap();
            let request = Request::builder()
                .method("POST")
                .uri("/internal/app-credential/resolve")
                .header("x-credential-timestamp", timestamp.to_string())
                .header("x-credential-nonce", nonce)
                .header("x-credential-signature", signature)
                .body(Body::from(BODY))
                .unwrap();
            app.oneshot(request).await.unwrap().status()
        }

        // 固定请求体供辅助函数使用；与上方 body 保持完全一致。
        static BODY: &[u8] = br#"{"appCode":"demo","userId":1001}"#;

        let no_signature = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/internal/test")
                    .body(Body::from(body.to_vec()))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status();
        assert_eq!(no_signature, StatusCode::UNAUTHORIZED);

        let bad = format!("bad-{unique}");
        assert_eq!(
            send(app.clone(), now, &bad, "wrong-key").await,
            StatusCode::UNAUTHORIZED
        );
        let expired = format!("old-{unique}");
        assert_eq!(
            send(app.clone(), now - 121, &expired, secret).await,
            StatusCode::UNAUTHORIZED
        );

        let replay = format!("ok-{unique}");
        nonces.push(replay.clone());
        assert_eq!(
            send(app.clone(), now, &replay, secret).await,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            send(app.clone(), now, &replay, secret).await,
            StatusCode::UNAUTHORIZED
        );

        let mut conn = robotech::redis::get_redis_conn().unwrap();
        for nonce in nonces {
            let key = format!(
                "{NONCE_KEY_PREFIX}{}:{nonce}",
                hex::encode(Sha256::digest(secret.as_bytes()))
            );
            let _: Option<usize> = redis::cmd("DEL").arg(key).query_async(&mut conn).await.ok();
        }
        if let Some(value) = previous {
            unsafe { std::env::set_var("APP_CREDENTIAL_SERVICE_KEY", value) };
        } else {
            unsafe { std::env::remove_var("APP_CREDENTIAL_SERVICE_KEY") };
        }
    }

    #[test]
    fn transition_accepts_shared_only_for_same_caller_and_rejects_other_role() {
        let canonical = "1\nnonce\nPOST\n/internal/app-credential/resolve\nhash";
        let shared_sig = sign("old-shared", canonical).unwrap();
        let gatex_sig = sign("new-gatex", canonical).unwrap();
        let uiam_sig = sign("new-uiam", canonical).unwrap();
        let candidates = vec!["new-gatex".to_string(), "old-shared".to_string()];
        assert!(match_secret(&candidates, canonical, &shared_sig).is_some());
        assert!(match_secret(&candidates, canonical, &gatex_sig).is_some());
        assert!(match_secret(&candidates, canonical, &uiam_sig).is_none());
        let dedicated_only = vec!["new-gatex".to_string()];
        assert!(match_secret(&dedicated_only, canonical, &shared_sig).is_none());
    }

    #[tokio::test]
    async fn caller_role_and_endpoint_are_bound() {
        use axum::Router;
        use axum::middleware::from_fn;
        use axum::routing::post;
        use tower::ServiceExt;

        let _guard = ENV_LOCK.lock().await;
        let old_gatex = std::env::var("APP_CREDENTIAL_GATEX_KEY").ok();
        let old_uiam = std::env::var("APP_CREDENTIAL_UIAM_KEY").ok();
        let old_shared = std::env::var("APP_CREDENTIAL_SERVICE_KEY").ok();
        unsafe { std::env::remove_var("APP_CREDENTIAL_SERVICE_KEY") };
        unsafe { std::env::set_var("APP_CREDENTIAL_GATEX_KEY", "gatex-test-key") };
        unsafe { std::env::set_var("APP_CREDENTIAL_UIAM_KEY", "uiam-test-key") };

        let resolve_path = "/internal/app-credential/resolve";
        let validate_path = "/internal/app-credential/validate-bindings";
        let gatex_routes = Router::new()
            .route(resolve_path, post(|| async { StatusCode::NO_CONTENT }))
            .layer(from_fn(verify_gatex_request));
        let uiam_routes = Router::new()
            .route(validate_path, post(|| async { StatusCode::NO_CONTENT }))
            .layer(from_fn(verify_uiam_request));
        let app = gatex_routes.merge(uiam_routes);

        let body = b"{}";
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        // 两个方向都必须在读取请求体/消耗 nonce 前被拒绝：uiam key 不能读凭证，
        // gatex key 也不能调用发布前绑定校验端点。
        for (label, path, signing_key, nonce) in [
            (
                "uiam_to_resolve",
                resolve_path,
                "uiam-test-key",
                "role-nonce-uiam",
            ),
            (
                "gatex_to_validate",
                validate_path,
                "gatex-test-key",
                "role-nonce-gatex",
            ),
        ] {
            let canonical = canonical_message(ts, nonce, "POST", path, body);
            let signature = sign(signing_key, &canonical).unwrap();
            let request = Request::builder()
                .method("POST")
                .uri(path)
                .header("x-credential-timestamp", ts.to_string())
                .header("x-credential-nonce", nonce)
                .header("x-credential-signature", signature)
                .body(Body::from(body.as_slice()))
                .unwrap();
            let status = app.clone().oneshot(request).await.unwrap().status();
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{label}");
        }

        for (key, previous) in [
            ("APP_CREDENTIAL_GATEX_KEY", old_gatex),
            ("APP_CREDENTIAL_UIAM_KEY", old_uiam),
            ("APP_CREDENTIAL_SERVICE_KEY", old_shared),
        ] {
            match previous {
                Some(value) => unsafe { std::env::set_var(key, value) },
                None => unsafe { std::env::remove_var(key) },
            }
        }
    }

    #[test]
    fn nonce_key_is_namespaced_by_secret_fingerprint() {
        let first = format!(
            "{NONCE_KEY_PREFIX}{}:nonce-1",
            hex::encode(Sha256::digest(b"first"))
        );
        let second = format!(
            "{NONCE_KEY_PREFIX}{}:nonce-1",
            hex::encode(Sha256::digest(b"second"))
        );
        assert_ne!(first, second);
        assert!(!first.contains("first"));
    }
}
