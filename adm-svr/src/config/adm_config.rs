//! # 管理后台业务配置
//!
//! 定义 adm 服务自身相关的配置项：JWT 签发密钥与有效期、会话空闲时长、
//! 重置口令的默认值、选项缓存的兜底刷新间隔。
//!
//! 「几次失败锁多久」这类**业务可调**的参数不放这里，放 `adm_option` 表
//! （见 [`crate::utils::adm_option_cache_utils`]）：改一次不用重启服务。

use arc_swap::ArcSwapOption;
use robotech::cfg::CfgError;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// 本配置在配置文件里的键名，用于热更新时判断「这一段有没有变」
pub const ADM_CONFIG_KEY: &str = "adm";

static ADM_CONFIG: ArcSwapOption<AdmConfig> = ArcSwapOption::const_empty();

/// # 获取业务配置
///
/// ## 返回值
/// * `Ok(Arc<AdmConfig>)` - 业务配置的只读引用
/// * `Err(CfgError)` - 业务配置尚未初始化
pub fn get_adm_config() -> Result<Arc<AdmConfig>, CfgError> {
    ADM_CONFIG
        .load_full()
        .ok_or(CfgError::NotInit("ADM config not initialized".to_string()))
}

/// # 写入业务配置
pub fn set_adm_config(config: &AdmConfig) {
    ADM_CONFIG.store(Some(Arc::new(config.clone())));
}

/// # 管理后台业务配置
///
/// 对应配置文件中的 `[adm]` 配置段。
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "kebab-case")]
pub struct AdmConfig {
    /// 重置口令时使用的默认口令（明文，仅用于生成初始摘要）
    #[serde(default = "default_password_default")]
    pub default_password: String,
    /// JWT 私钥（PKCS#8 PEM）或其文件路径
    ///
    /// ES512/P-521 私钥，只对 adm 可见；gatex 只拿公钥验签。
    /// 换掉它等于让所有已发出的令牌立即失效。
    #[serde(default = "jwt_private_key_default")]
    pub jwt_private_key: String,
    /// JWT audience，gatex 验签时按同一个值校验
    #[serde(default = "jwt_aud_default")]
    pub jwt_aud: String,
    /// 令牌绝对上限（毫秒）
    ///
    /// 从签发时刻算起，**不因活跃而延长**；到期必须重新登录。
    /// 这是 Redis 会话数据丢失时的最后防线。默认 12 小时。
    #[serde(default = "token_ttl_ms_default")]
    pub token_ttl_ms: u64,
    /// 会话空闲时长（毫秒）
    ///
    /// 每请求由 gatex `EXPIRE` 续期；不活跃这么久即失效。默认 30 分钟。
    #[serde(default = "session_idle_ms_default")]
    pub session_idle_ms: u64,
    /// 选项缓存的兜底刷新间隔（毫秒）
    ///
    /// 本进程改 `adm_option` 会立即刷新快照，这个定时器只负责收敛**别的节点**
    /// 的改动。默认 60 秒：登录锁定阈值改错了，最多一分钟就全集群生效。
    #[serde(default = "option_refresh_ms_default")]
    pub option_refresh_ms: u64,
}

/// 默认重置口令
const DEFAULT_PASSWORD_DEFAULT: &str = "123456";
/// 默认私钥：留空，生产必须显式配置；留空时启动警告且不签得出令牌
const JWT_PRIVATE_KEY_DEFAULT: &str = "";
/// 默认 audience：与旧 admAuth 一致
const JWT_AUD_DEFAULT: &str = "admAuth";
/// 默认令牌绝对上限：12 小时
const TOKEN_TTL_MS_DEFAULT: u64 = 12 * 60 * 60 * 1000;
/// 默认会话空闲时长：30 分钟
const SESSION_IDLE_MS_DEFAULT: u64 = 30 * 60 * 1000;
/// 默认选项缓存兜底刷新间隔：60 秒
const OPTION_REFRESH_MS_DEFAULT: u64 = 60 * 1000;

impl Default for AdmConfig {
    fn default() -> AdmConfig {
        AdmConfig {
            default_password: default_password_default(),
            jwt_private_key: jwt_private_key_default(),
            jwt_aud: jwt_aud_default(),
            token_ttl_ms: token_ttl_ms_default(),
            session_idle_ms: session_idle_ms_default(),
            option_refresh_ms: option_refresh_ms_default(),
        }
    }
}

impl AdmConfig {
    /// # 是否配了 JWT 私钥
    pub fn jwt_private_key_configured(&self) -> bool {
        !self.jwt_private_key.trim().is_empty()
    }
}

fn default_password_default() -> String {
    DEFAULT_PASSWORD_DEFAULT.to_string()
}

fn jwt_private_key_default() -> String {
    JWT_PRIVATE_KEY_DEFAULT.to_string()
}

fn jwt_aud_default() -> String {
    JWT_AUD_DEFAULT.to_string()
}

fn token_ttl_ms_default() -> u64 {
    TOKEN_TTL_MS_DEFAULT
}

fn session_idle_ms_default() -> u64 {
    SESSION_IDLE_MS_DEFAULT
}

fn option_refresh_ms_default() -> u64 {
    OPTION_REFRESH_MS_DEFAULT
}
