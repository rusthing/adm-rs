//! # 权限快照推送通知
//!
//! adm 在权限/角色/路由变更后，主动 POST 各网关的内部重载入口；失败只告警，
//! 由网关按 `authz-refresh-ms` 轮询兜底。推送是 fire-and-forget，不阻塞事务。

use std::time::Duration;
use tracing::{info, warn};

/// 网关重载入口的令牌头，需与网关 `authz-reload-token` 校验一致。
const GATEWAY_RELOAD_TOKEN_HEADER: &str = "x-authz-reload-token";

/// 通知所有已配置网关立即重载权限快照。
///
/// 无配置、无异步 runtime 时静默跳过；单个网关失败不影响其它网关。
pub fn notify_gateways(reason: &str) {
    let Ok(config) = crate::config::get_app_config() else {
        return;
    };
    let urls = config.auth.gateway_reload_urls.clone();
    if urls.is_empty() {
        return;
    }
    let token = config.auth.gateway_reload_token.clone();
    let timeout = Duration::from_millis(config.auth.gateway_reload_timeout_ms.max(100));
    let reason = reason.to_string();
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        warn!(%reason, "没有异步 runtime，跳过网关重载推送");
        return;
    };
    handle.spawn(async move {
        let client = match reqwest::Client::builder().timeout(timeout).build() {
            Ok(client) => client,
            Err(error) => {
                warn!(%reason, %error, "创建网关重载客户端失败");
                return;
            }
        };
        for url in urls {
            let result = client
                .post(&url)
                .header(GATEWAY_RELOAD_TOKEN_HEADER, &token)
                .json(&serde_json::json!({ "reason": reason }))
                .send()
                .await;
            match result {
                Ok(response) if response.status().is_success() => {
                    info!(%reason, %url, "已推送网关重载");
                }
                Ok(response) => {
                    warn!(%reason, %url, status = %response.status(), "网关重载推送返回非 2xx");
                }
                Err(error) => {
                    warn!(%reason, %url, %error, "网关重载推送失败，等待轮询兜底");
                }
            }
        }
    });
}
