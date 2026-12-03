//! # 权限快照写入 Redis
//!
//! adm 是权限快照的**唯一写入方**。变更后按固定顺序写 Redis：
//!
//! ```text
//! INCR {prefix}:current              # 分配单调递增版本号
//!   → SET {prefix}:snapshot:{v} ...  # 写版本键（带 TTL）
//!   → PUBLISH {prefix}:changed v     # 通知网关重载
//! ```
//!
//! 结构与 key 规则是唯一契约，见 gatex 仓库 `doc/authz-snapshot-contract.md`。
//! 写入是 fire-and-forget：失败只告警，不阻塞业务事务；网关保留旧快照继续判，
//! 下一次变更会重新写入。

use crate::svc::AdmRouteRegistrySvc;
use tracing::{info, warn};

/// 默认 key 前缀，必须与 gatex 的 `auth.authz-key-prefix` 一致。
const DEFAULT_KEY_PREFIX: &str = "adm:authz";

/// 归一化前缀：去掉空白与结尾分隔符；空值回退默认前缀。
fn normalize_prefix(prefix: &str) -> String {
    let trimmed = prefix.trim().trim_end_matches(':');
    if trimmed.is_empty() {
        DEFAULT_KEY_PREFIX.to_string()
    } else {
        trimmed.to_string()
    }
}

fn pointer_key(prefix: &str) -> String {
    format!("{prefix}:current")
}

fn version_key(prefix: &str, version: u64) -> String {
    format!("{prefix}:snapshot:{version}")
}

fn channel(prefix: &str) -> String {
    format!("{prefix}:changed")
}

/// # 写入快照并发布变更通知
///
/// 供权限/角色/路由变更与启动时调用。无异步 runtime 或配置不可用时只告警。
pub fn publish_authz_snapshot(reason: &str) {
    let Ok(config) = crate::config::get_app_config() else {
        return;
    };
    let prefix = normalize_prefix(&config.auth.authz_key_prefix);
    let ttl = config.auth.authz_snapshot_ttl_secs.max(1);
    let reason = reason.to_string();
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        warn!(%reason, "没有异步 runtime，跳过权限快照写入");
        return;
    };
    handle.spawn(async move {
        if let Err(error) = write_snapshot(&prefix, ttl, &reason).await {
            warn!(%reason, %error, "写入权限快照失败，网关继续使用旧快照");
        }
    });
}

async fn write_snapshot(prefix: &str, ttl: u64, reason: &str) -> Result<(), String> {
    let mut conn = robotech::redis::get_redis_conn()
        .map_err(|error| format!("获取 Redis 连接失败: {error}"))?;

    // 1) 分配版本：INCR 保证严格单调，多副本并发也不会重复/回退。
    let pointer = pointer_key(prefix);
    let version: u64 = redis::cmd("INCR")
        .arg(&pointer)
        .query_async(&mut conn)
        .await
        .map_err(|error| format!("分配快照版本失败: {error}"))?;

    // 2) 按版本生成快照并写版本键。
    let snapshot = AdmRouteRegistrySvc::build_snapshot(version)
        .await
        .map_err(|error| format!("生成权限快照失败: {error}"))?;
    let json = serde_json::to_string(&snapshot)
        .map_err(|error| format!("序列化权限快照失败: {error}"))?;
    let key = version_key(prefix, version);
    let _: () = redis::cmd("SET")
        .arg(&key)
        .arg(&json)
        .arg("EX")
        .arg(ttl)
        .query_async(&mut conn)
        .await
        .map_err(|error| format!("写入快照版本键 {key} 失败: {error}"))?;

    // 3) 通知网关重载；写版本键失败时不会走到这里。
    let _: i64 = redis::cmd("PUBLISH")
        .arg(channel(prefix))
        .arg(version)
        .query_async(&mut conn)
        .await
        .map_err(|error| format!("发布快照变更通知失败: {error}"))?;

    info!(version, prefix, %reason, "已写入权限快照并发布变更通知");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_命名与契约一致() {
        assert_eq!(pointer_key("adm:authz"), "adm:authz:current");
        assert_eq!(version_key("adm:authz", 42), "adm:authz:snapshot:42");
        assert_eq!(channel("adm:authz"), "adm:authz:changed");
    }

    #[test]
    fn 空前缀回退默认值且去掉结尾分隔符() {
        assert_eq!(normalize_prefix(""), DEFAULT_KEY_PREFIX);
        assert_eq!(normalize_prefix("  "), DEFAULT_KEY_PREFIX);
        assert_eq!(normalize_prefix("adm:authz:"), "adm:authz");
        assert_eq!(normalize_prefix(" dev:authz "), "dev:authz");
    }
}
