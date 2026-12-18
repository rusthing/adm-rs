//! # 访问令牌（JWT ES512）与会话
//!
//! ## 分工
//!
//! * **adm 签、gatex 验**：私钥只在 adm，gatex 只拿公钥。签名格式由
//!   [`wheel_rs::jwt_es512`] 统一实现，两边不会漂移。
//! * **claims 对齐旧版**：`sub` + 旧 `UiamUserJwtVo` 的 8 个用户字段，再加
//!   `jti`（= `adm_login_log.id`，会话标识）和 `typ=access`，用于网关做撤销
//!   和区分 token 类型。
//! * **会话在 Redis**：`adm:sess:active:{jti}` 的 TTL 就是空闲时长，网关每次
//!   请求 `EXPIRE` 续期。登出 `DEL` 即刻失效；不活跃则 TTL 自己到期。
//! * **在线集合**：`adm:sess:online` 是有序集合，member = `jti`、score = 空闲到期
//!   时刻，由网关每请求 `ZADD`（登录时本模块补一次）。adm 的「在线用户」页与
//!   同时在线数限额都读它；登出 / 顶号 / 强制下线 / 超时结算时 `ZREM`。
//!
//! ## 为什么没有 refresh token
//!
//! 活跃会话本身就在滑动：每请求续期，所以不需要单独的 refresh 凭证。
//! 代价是没有「续期凭证」这一层，于是 token 的 `exp`（默认 12 小时）成了
//! **活跃会话唯一的硬终点**：Redis 的 `EXPIRE` 只会把会话无限续下去，永远不会
//! 先到；`redis-failure = allow` 时 Redis 挂掉更会直接跳过会话检查，只剩验签。
//! 所以这个 `exp` 不是保险丝，而是「一个人连续干满 12 小时也必须重新登录」
//! 这条策略本身。要放宽就调 `adm_option.token_ttl_ms`，别删 claim——
//! `wheel_rs::jwt_es512::verify` 必读 `exp`，缺了按无效令牌处理。
//!
//! ## 网关注入的头
//!
//! 验签通过后网关写两个头：`X-User-Id`（= `sub`）和 `X-Session-Id`（= `jti`）。
//! 业务中间件只读 `X-User-Id` 做身份，`X-Session-Id` 只进操作审计的
//! `login_log_id`，让一条操作能回到具体会话与设备。
//! **会话 ID 不是凭证**：它不能换令牌、不能越权，撤销会话一律自己验签取 `jti`
//! （见 [`crate::utils::adm_jwt_key::token_jti`]），不接受请求头里的值。
//! 签名密钥的加载、自动生成与热轮换在 [`crate::utils::adm_jwt_key`]，
//! 本模块只用它签令牌。

use crate::mo::adm_user;
use crate::utils::adm_jwt_key;
use crate::utils::adm_option_cache_utils::{
    get_jwt_aud, get_session_init_ttl_ms, get_token_ttl_ms,
};
use robotech::cache::distributed::redis::RedisCache;
use robotech::redis::get_redis_conn;
use robotech::svc::SvcError;
use sea_orm::{ColumnTrait, QueryFilter};
use serde_json::{Map, Value};
use tracing::warn;
use wheel_rs::jwt_es512::{self, JwtEs512Error};
use wheel_rs::time_utils::now_ms;

/// 会话键前缀，后面拼 `jti`。网关用同一个前缀做 `EXPIRE`。
pub const SESSION_KEY_PREFIX: &str = "adm:sess:active:";

/// 最后活跃元数据前缀。
///
/// 活跃键会在空闲超时后被 Redis 删除， adm 不能在删除后才读取最后活跃时间，
/// 因此另留一份 TTL 更长的元数据，供超时结算写出准确的 `logout_ms`。
pub const SESSION_ACTIVITY_PREFIX: &str = "adm:sess:last:";

/// 在线会话集合，gatex 每次续期时写入，键名必须与网关 `SESSION_ONLINE_KEY` 一致。
///
/// 有序集合：member = `jti`，score = 该会话的空闲到期时刻（毫秒）。
/// - 计数与列表直接 `ZCOUNT` / `ZRANGEBYSCORE now..+inf`，O(log N)，不用扫库；
/// - 过期成员靠 score 天然排除，物理清理见 [`trim_online`]；
/// - 网关没升级（不写这个键）时读取会得到空集合，调用方按登录日志兜底。
pub const SESSION_ONLINE_KEY: &str = "adm:sess:online";

/// 网关写入、adm 读取的会话活跃信息。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionActivity {
    /// 最近一次通过网关鉴权的请求时间（毫秒）
    pub last_active_ms: u64,
    /// 该次请求使用的空闲超时（毫秒），来自 gatex `session-idle-secs`
    pub idle_ms: u64,
}

/// Web 端会话 Cookie 名，gatex `[auth].token-cookie-name` 必须是同名
pub const AUTH_COOKIE_NAME: &str = "adm_auth_token";

/// # 登录成功时下发的会话 Cookie
///
/// HttpOnly 让页面脚本读不到令牌（Unity / 移动 App 仍从登录 JSON 里取 token
/// 走 Bearer）；`SameSite=Lax` 配合 gatex 的 Origin 校验挡 CSRF。
pub fn auth_cookie(token: &str, max_age_secs: u64) -> String {
    let secure = cookie_secure_suffix();
    format!(
        "{AUTH_COOKIE_NAME}={token}; Path=/; Max-Age={max_age_secs}; HttpOnly; SameSite=Lax{secure}"
    )
}

/// # 登出时清除会话 Cookie
pub fn clear_auth_cookie() -> String {
    let secure = cookie_secure_suffix();
    format!("{AUTH_COOKIE_NAME}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax{secure}")
}

/// # 会话 Cookie 的 `Secure` 后缀
///
/// 由 `[auth] cookie-secure` 控制（默认 `true`）；`profile = dev` 始终不加，
/// 方便本地 HTTP 调试。纯 HTTP 入口要在配置里显式关掉，否则浏览器不会保存 Cookie。
fn cookie_secure_suffix() -> &'static str {
    let secure = crate::config::get_app_config()
        .map(|config| !config.is_dev() && config.auth.cookie_secure)
        .unwrap_or(true);
    if secure { "; Secure" } else { "" }
}

/// # 令牌与会话工具
pub struct AdmTokenUtils;

/// # 重新加载签名密钥
///
/// 选项缓存的周期刷新会调它，顺带把「换过私钥的密钥文件」读进来：轮换私钥
/// 不用重启进程。真正的加载逻辑在 [`adm_jwt_key::reload`]。
pub fn rebuild_signing_key() {
    adm_jwt_key::reload();
}

impl AdmTokenUtils {
    /// # 签发 access token
    ///
    /// ## 参数
    /// * `user` - 用户 model（claims 的用户字段从这里投影）
    /// * `login_log_id` - 会话 ID，写进 `jti`
    ///
    /// ## 返回值
    /// * `Ok((String, u64))` - 令牌与到期时间戳（毫秒）
    pub fn issue(user: &adm_user::Model, login_log_id: u64) -> Result<(String, u64), SvcError> {
        let now_secs = (now_ms() / 1000) as i64;
        // 硬上限：账号级 session_ttl_ms 优先，为空/非法回落全局 token_ttl_ms
        let ttl_ms = user
            .session_ttl_ms
            .filter(|v| *v > 0)
            .map(|v| v as u64)
            .unwrap_or_else(get_token_ttl_ms);
        let ttl_secs = (ttl_ms / 1000).max(1) as i64;

        let mut claims = Map::new();
        // sub 必须是字符串（JWT 规范 + 旧 UiamUserJwtVo 的 String.valueOf）
        claims.insert("sub".into(), Value::String(user.id.to_string()));
        claims.insert("jti".into(), Value::String(login_log_id.to_string()));
        claims.insert("typ".into(), Value::String("access".into()));
        claims.insert("aud".into(), Value::String(get_jwt_aud()));
        claims.insert("iat".into(), Value::from(now_secs));
        claims.insert("nbf".into(), Value::from(now_secs - 60));
        claims.insert("exp".into(), Value::from(now_secs + ttl_secs));
        // 空闲超时：账号级 session_idle_ms 优先；未配置则不写 claim，网关回落全局 session-idle-secs
        if let Some(idle_ms) = user.session_idle_ms.filter(|v| *v > 0) {
            claims.insert("idleMs".into(), Value::from(idle_ms));
        }
        claims.insert("nonce".into(), Value::String(jwt_es512::new_nonce()));

        // 旧版 8 字段投影；字段为空就不写，和旧实现一致。
        put_string(&mut claims, "accountName", Some(&user.name));
        put_string(&mut claims, "name", Some(&user.name));
        put_string(&mut claims, "nickname", user.nick_name.as_deref());
        put_string(&mut claims, "email", user.email.as_deref());
        if user.email.is_some() {
            claims.insert("email_verified".into(), Value::Bool(user.email_verified));
        }
        put_string(&mut claims, "phone_number", user.mobile.as_deref());
        if user.mobile.is_some() {
            claims.insert(
                "phone_number_verified".into(),
                Value::Bool(user.mobile_verified),
            );
        }

        let key = adm_jwt_key::signing_key()?;
        let token = jwt_es512::sign(&Value::Object(claims), &key).map_err(token_error)?;
        Ok((token, (now_secs + ttl_secs) as u64 * 1000))
    }

    /// # 新建会话
    ///
    /// 登录写库成功后调用；TTL 用配置的空闲时长。Redis 不可用时**不返回错误**：
    /// 令牌已经签出去了，这里失败只是让这次登录退化成「不活跃就靠绝对上限兜底」，
    /// 总比把一次成功登录变成 500 好。
    pub async fn activate(jti: u64) {
        // 空闲时长只在 gatex 配：它每请求 EXPIRE 同一个键，是唯一生效的空闲时长。
        // 这里只写「登录到首个网关请求」之间的初值：登录路由是 public，不走认证管线，
        // 网关不会为它 EXPIRE；若拿令牌绝对上限（12h）当初值，登录后一直不发请求的
        // 会话就会白活 12 小时，空闲时钟根本没有启动。取 30 分钟，并再压一次令牌上限。
        let init_ttl_ms = get_session_init_ttl_ms().min(get_token_ttl_ms());
        let ttl = std::time::Duration::from_secs((init_ttl_ms / 1000).max(1));
        let key = session_key(jti);
        if let Err(e) = RedisCache::set(&key, &"1", Some(ttl)).await {
            warn!("建立会话失败 jti={jti}: {e}");
        }
        // 登录本身就是一次活跃。首个网关请求到来前若已超时，也能算出准确结束时间。
        // 元数据保留到令牌绝对有效期之后，避免活跃键过期后丢失最后活跃时间。
        let activity = SessionActivity {
            last_active_ms: now_ms(),
            idle_ms: get_session_init_ttl_ms(),
        };
        if let Err(e) = Self::save_activity(jti, &activity).await {
            warn!("建立会话活跃元数据失败 jti={jti}: {e}");
        }
        // 登录路由不经过网关，网关不会替它写在线集合；这里补一次，否则「刚登录、
        // 还没发过任何请求」的会话在在线用户页里会缺席。
        Self::mark_online(jti, now_ms().saturating_add(init_ttl_ms))
            .await;
    }

    /// # 把会话登记到在线集合
    ///
    /// `expire_ms` 是空闲到期时刻：登录时用「登录时间 + 会话初值」，网关每次续期
    /// 会覆盖成「本次请求 + 空闲时长」。Redis 故障只告警——在线集合是观测与限额的
    /// 辅助数据，不能因为它写不进去就把一次成功的登录变成失败。
    pub async fn mark_online(jti: u64, expire_ms: u64) {
        let mut conn = match get_redis_conn() {
            Ok(conn) => conn,
            Err(error) => {
                warn!("登记在线会话失败 jti={jti}: Redis 连接不可用: {error}");
                return;
            }
        };
        let result: redis::RedisResult<i64> = redis::cmd("ZADD")
            .arg(SESSION_ONLINE_KEY)
            .arg(expire_ms as i64)
            .arg(jti.to_string())
            .query_async(&mut conn)
            .await;
        if let Err(error) = result {
            warn!("登记在线会话失败 jti={jti}: {error}");
        }
    }

    /// # 从在线集合里移除会话
    ///
    /// 登出、被顶号、强制下线、空闲超时结算都要调；失败只告警——成员会在
    /// [`trim_online`] 按 score 过期清理，最坏情况只是多留一条已死的记录。
    pub async fn mark_offline(jti: u64) {
        let mut conn = match get_redis_conn() {
            Ok(conn) => conn,
            Err(error) => {
                warn!("移除在线会话失败 jti={jti}: Redis 连接不可用: {error}");
                return;
            }
        };
        let result: redis::RedisResult<i64> = redis::cmd("ZREM")
            .arg(SESSION_ONLINE_KEY)
            .arg(jti.to_string())
            .query_async(&mut conn)
            .await;
        if let Err(error) = result {
            warn!("移除在线会话失败 jti={jti}: {error}");
        }
    }

    /// # 当前在线会话数
    ///
    /// 按 `score >= now` 统计，即「空闲到期时刻还没到」的会话。
    /// Redis 不可用返回 `None`，调用方据此跳过限额判定而不是把登录全挡掉。
    pub async fn online_count(now: u64) -> Option<u64> {
        let mut conn = get_redis_conn().ok()?;
        redis::cmd("ZCOUNT")
            .arg(SESSION_ONLINE_KEY)
            .arg(now as i64)
            .arg("+inf")
            .query_async(&mut conn)
            .await
            .ok()
    }

    /// # 当前在线会话明细
    ///
    /// ## 返回值
    /// * `Some(Vec<(jti, 空闲到期毫秒)>)` - 按到期时刻升序（最可能先掉线的在前）
    /// * `None` - Redis 不可用，或网关还没写过这个键（旧网关部署）
    pub async fn online_members(now: u64, limit: usize) -> Option<Vec<(u64, u64)>> {
        let mut conn = get_redis_conn().ok()?;
        let exists: i64 = redis::cmd("EXISTS")
            .arg(SESSION_ONLINE_KEY)
            .query_async(&mut conn)
            .await
            .ok()?;
        if exists == 0 {
            // 键不存在 = 网关没升级到写在线集合的版本，交给调用方按登录日志兜底
            return None;
        }
        let raw: Vec<String> = redis::cmd("ZRANGEBYSCORE")
            .arg(SESSION_ONLINE_KEY)
            .arg(now as i64)
            .arg("+inf")
            .arg("WITHSCORES")
            .arg("LIMIT")
            .arg(0)
            .arg(limit as i64)
            .query_async(&mut conn)
            .await
            .ok()?;
        let mut members = Vec::with_capacity(raw.len() / 2);
        for pair in raw.chunks(2) {
            let [member, score] = pair else { continue };
            let (Ok(jti), Ok(score)) = (member.parse::<u64>(), score.parse::<u64>()) else {
                continue;
            };
            members.push((jti, score));
        }
        Some(members)
    }

    /// # 清理已过期的在线成员
    ///
    /// 网关每请求只做 `ZADD`，不删成员；过期成员靠 score 过滤，物理清理放在
    /// adm 的结算任务里按轮执行，避免给每个请求再挂一条 `ZREMRANGEBYSCORE`。
    pub async fn trim_online(now: u64) {
        let Ok(mut conn) = get_redis_conn() else {
            return;
        };
        let result: redis::RedisResult<i64> = redis::cmd("ZREMRANGEBYSCORE")
            .arg(SESSION_ONLINE_KEY)
            .arg("-inf")
            .arg(format!("({now}"))
            .query_async(&mut conn)
            .await;
        if let Err(error) = result {
            warn!("清理在线会话集合失败: {error}");
        }
    }

    /// 写入最后活跃元数据；TTL 至少覆盖令牌绝对有效期，预留结算扫描窗口。
    pub async fn save_activity(jti: u64, activity: &SessionActivity) -> anyhow::Result<()> {
        let ttl_ms = get_token_ttl_ms()
            .max(activity.idle_ms)
            .saturating_add(24 * 60 * 60 * 1000);
        RedisCache::set(
            &activity_key(jti),
            activity,
            Some(std::time::Duration::from_millis(ttl_ms.max(1000))),
        )
        .await
    }

    /// 读取最后活跃元数据；旧会话或 Redis 故障时返回 None，由结算逻辑走兜底口径。
    pub async fn get_activity(jti: u64) -> Option<SessionActivity> {
        match RedisCache::get::<SessionActivity>(&activity_key(jti)).await {
            Ok(activity) => activity,
            Err(error) => {
                warn!("读取会话活跃元数据失败 jti={jti}: {error}");
                None
            }
        }
    }

    /// 清理活跃校验键与最后活跃元数据。
    pub async fn clear_activity(jti: u64) {
        if let Err(error) = RedisCache::del(&activity_key(jti)).await {
            warn!("清理会话活跃元数据失败 jti={jti}: {error}");
        }
    }

    /// # 撤销单个会话
    ///
    /// 登出先删 Redis 再回写 `logout_ms`：反过来的话日志写着已登出、令牌还能用。
    pub async fn revoke(jti: u64) -> Result<(), SvcError> {
        RedisCache::del(&session_key(jti))
            .await
            .map(|_| ())
            .map_err(|e| SvcError::Runtime(anyhow::anyhow!("撤销会话失败: {e}")))?;
        Self::clear_activity(jti).await;
        Self::mark_offline(jti).await;
        Ok(())
    }

    /// # 撤销某用户的全部会话
    ///
    /// 改密和停用账号时调用。用 `adm_login_log` 找该用户未登出的会话，逐个 DEL。
    /// 低频操作，不追求批量优化。
    pub async fn revoke_all(user_id: u64) -> Result<(), SvcError> {
        use crate::dao::AdmLoginLogDao;
        use robotech::dao::begin_transaction;
        use sea_orm::{ActiveValue, EntityTrait, Set};
        use wheel_rs::time_utils::now_ms;

        let db = robotech::db::get_db_conn()?;
        let tx = begin_transaction(db.as_ref()).await?;
        let logs = crate::mo::adm_login_log::Entity::find()
            .filter(crate::mo::adm_login_log::Column::UserId.eq(user_id as i64))
            .filter(crate::mo::adm_login_log::Column::LogoutMs.is_null())
            .all(&tx)
            .await
            .map_err(|e| SvcError::Runtime(anyhow::anyhow!("查询活跃会话失败: {e}")))?;
        let now = now_ms() as i64;
        let ids: Vec<u64> = logs.iter().map(|log| log.id as u64).collect();
        for log in logs {
            let mut active: crate::mo::adm_login_log::ActiveModel = log.into();
            active.logout_ms = Set(Some(now));
            active.logout_reason = Set(Some("revoked".to_string()));
            active.updater_id = Set(0);
            active.update_ms = ActiveValue::NotSet;
            AdmLoginLogDao::update(active, &tx).await?;
        }
        robotech::dao::commit_transaction(tx).await?;
        for id in ids {
            Self::revoke(id).await?;
        }
        Ok(())
    }
}

fn put_string(claims: &mut Map<String, Value>, name: &str, value: Option<&str>) {
    if let Some(value) = value {
        claims.insert(name.into(), Value::String(value.to_string()));
    }
}

fn session_key(jti: u64) -> String {
    format!("{SESSION_KEY_PREFIX}{jti}")
}

fn activity_key(jti: u64) -> String {
    format!("{SESSION_ACTIVITY_PREFIX}{jti}")
}

fn token_error(e: JwtEs512Error) -> SvcError {
    SvcError::Runtime(anyhow::anyhow!("签发令牌失败: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_key_is_stable() {
        assert_eq!(session_key(42), "adm:sess:active:42");
    }
}
