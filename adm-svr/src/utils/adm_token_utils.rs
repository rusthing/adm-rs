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
//!
//! ## 为什么没有 refresh token
//!
//! 活跃会话本身就在滑动：每请求续期，所以不需要单独的 refresh 凭证。
//! token 的 `exp` 是绝对上限（默认 12 小时），只作为 Redis 数据丢失时
//! 的最后防线，正常路径下不会先到。
//!
//! ## 网关注入的头
//!
//! 验签通过后网关写 `X-User-Id`（= `sub`）和 `X-Session-Id`（= `jti`）。
//! adm 的业务中间件只读这两个头，不再解析 token。

use crate::config::get_adm_config;
use crate::mo::adm_user;
use robotech::cache::distributed::redis::RedisCache;
use robotech::svc::SvcError;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde_json::{Map, Value};
use std::sync::OnceLock;
use tracing::warn;
use wheel_rs::jwt_es512::{self, JwtEs512Error, SigningKey};
use wheel_rs::time_utils::now_ms;

/// 会话键前缀，后面拼 `jti`。网关用同一个前缀做 `EXPIRE`。
pub const SESSION_KEY_PREFIX: &str = "adm:sess:active:";

/// 网关注入的会话头名，logout 从这里取 jti
pub const SESSION_ID_HEADER_NAME: &str = "X-Session-Id";

/// # 令牌与会话工具
pub struct AdmTokenUtils;

static SIGNING_KEY: OnceLock<Result<SigningKey, String>> = OnceLock::new();

/// dev-bypass 模式下未配置私钥时用的测试密钥（P-521 / PKCS#8）。
/// 只在 dev 生效；prod 由启动校验拦住。
const DEV_TEST_PRIVATE_KEY: &str = "-----BEGIN PRIVATE KEY-----\n\
    MIHuAgEAMBAGByqGSM49AgEGBSuBBAAjBIHWMIHTAgEBBEIBdgzct0LuYWgUiPNm\n\
    ztbadxQvHX5Hi8QAcM1XxNId6PMsWbFdyi6PYSrB3kv6O6wyLflyOMItEKh6qbd4\n\
    Qnix2qShgYkDgYYABAB1kfDDdH9kGWqmCYA7eJuPBKUIn5Q3jvT3s740tIaqBCft\n\
    7PfCV0L1EbQhT47xYdKw+mxA60lg4vKe03Ftj2uomgE8HeKu6MbUkqFdBNk4Y9ad\n\
    p0Z87KuO9yiDBvwvBopgRWylYFY7ZCSH2Mj3xeMMgiWtnxSXH90/6apxi/ZxCzpG\n\
    0w==\n\
    -----END PRIVATE KEY-----\n";

/// 读取并缓存签名密钥。解析失败记一次，后续直接复用错误，不反复打日志。
fn signing_key() -> Result<&'static SigningKey, SvcError> {
    let result = SIGNING_KEY.get_or_init(|| {
        let config = match get_adm_config() {
            Ok(config) => config,
            Err(e) => return Err(format!("读取 adm 配置失败: {e}")),
        };
        if !config.jwt_private_key_configured() {
            // dev-bypass 模式下前端不发令牌，但登录接口仍会签发。给一个固定测试密钥，
            // 让本地能跑通完整流程； prod 环境由 validate_auth_config 拦住，不会走到这里。
            if crate::config::dev_bypass_enabled() {
                warn!("adm.jwt-private-key 未配置，dev 模式使用内置测试密钥");
                return jwt_es512::load_signing_key(DEV_TEST_PRIVATE_KEY)
                    .map_err(|e| format!("解析内置测试私钥失败: {e}"));
            }
            return Err("adm.jwt-private-key 未配置".to_string());
        }
        // 配置项既可以是内联 PEM，也可以是文件路径（以 -----BEGIN 开头视为 PEM）
        let pem = if config.jwt_private_key.trim_start().starts_with("-----BEGIN") {
            config.jwt_private_key.clone()
        } else {
            match std::fs::read_to_string(&config.jwt_private_key) {
                Ok(pem) => pem,
                Err(e) => return Err(format!("读取 JWT 私钥文件失败: {e}")),
            }
        };
        jwt_es512::load_signing_key(&pem).map_err(|e| format!("解析 JWT 私钥失败: {e}"))
    });
    result
        .as_ref()
        .map_err(|e| SvcError::Runtime(anyhow::anyhow!("{e}")))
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
    let config = get_adm_config()?;
    let now_secs = (now_ms() / 1000) as i64;
    let ttl_secs = (config.token_ttl_ms / 1000).max(1) as i64;

    let mut claims = Map::new();
    // sub 必须是字符串（JWT 规范 + 旧 UiamUserJwtVo 的 String.valueOf）
    claims.insert("sub".into(), Value::String(user.id.to_string()));
    claims.insert("jti".into(), Value::String(login_log_id.to_string()));
    claims.insert("typ".into(), Value::String("access".into()));
    claims.insert("aud".into(), Value::String(config.jwt_aud.clone()));
    claims.insert("iat".into(), Value::from(now_secs));
    claims.insert("nbf".into(), Value::from(now_secs - 60));
    claims.insert("exp".into(), Value::from(now_secs + ttl_secs));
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
        claims.insert("phone_number_verified".into(), Value::Bool(user.mobile_verified));
    }

    let token =
        jwt_es512::sign(&Value::Object(claims), signing_key()?).map_err(token_error)?;
    Ok((token, (now_secs + ttl_secs) as u64 * 1000))
}

/// # 新建会话
///
/// 登录写库成功后调用；TTL 用配置的空闲时长。Redis 不可用时**不返回错误**：
/// 令牌已经签出去了，这里失败只是让这次登录退化成「不活跃就靠绝对上限兜底」，
/// 总比把一次成功登录变成 500 好。
pub async fn activate(jti: u64) {
    let ttl_secs = (get_adm_config()
        .map(|config| config.session_idle_ms / 1000)
        .unwrap_or(1800))
    .max(1);
    let key = session_key(jti);
    if let Err(e) = RedisCache::set(&key, &"1", Some(std::time::Duration::from_secs(ttl_secs))).await
    {
        warn!("建立会话失败 jti={jti}: {e}");
    }
}

/// # 撤销单个会话
///
/// 登出先删 Redis 再回写 `logout_ms`：反过来的话日志写着已登出、令牌还能用。
pub async fn revoke(jti: u64) -> Result<(), SvcError> {
    RedisCache::del(&session_key(jti))
        .await
        .map(|_| ())
        .map_err(|e| SvcError::Runtime(anyhow::anyhow!("撤销会话失败: {e}")))
}

/// # 撤销某用户的全部会话
///
/// 改密和停用账号时调用。用 `adm_login_log` 找该用户未登出的会话，逐个 DEL。
/// 低频操作，不追求批量优化。
pub async fn revoke_all(user_id: u64) -> Result<(), SvcError> {
    let db = robotech::db::get_db_conn()?;
    let logs = crate::mo::adm_login_log::Entity::find()
        .filter(crate::mo::adm_login_log::Column::UserId.eq(user_id as i64))
        .filter(crate::mo::adm_login_log::Column::LogoutMs.is_null())
        .all(db.as_ref())
        .await
        .map_err(|e| SvcError::Runtime(anyhow::anyhow!("查询活跃会话失败: {e}")))?;
    for log in logs {
        Self::revoke(log.id as u64).await?;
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
