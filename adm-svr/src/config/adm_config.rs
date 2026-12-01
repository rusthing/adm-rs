//! # 管理后台业务配置
//!
//! 这里只放**进程级**参数：重置口令默认值、选项缓存的兜底刷新间隔。
//!
//! 认证相关参数（JWT 私钥 / audience / 令牌绝对上限）全部放 `adm_option` 表，
//! 由 [`crate::utils::adm_option_cache_utils`] 热更新：改一次不用重启，也不会
//! 把私钥打进启动日志。会话空闲时长只在 gatex 侧配——网关每请求 `EXPIRE`，
//! 它是唯一生效的空闲时长。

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
    /// 选项缓存的兜底刷新间隔（毫秒）
    ///
    /// 本进程改 `adm_option` 会立即刷新快照，这个定时器只负责收敛**别的节点**
    /// 的改动。默认 60 秒：登录锁定阈值改错了，最多一分钟就全集群生效。
    #[serde(default = "option_refresh_ms_default")]
    pub option_refresh_ms: u64,
}

/// 默认重置口令
const DEFAULT_PASSWORD_DEFAULT: &str = "123456";
/// 默认选项缓存兜底刷新间隔：60 秒
const OPTION_REFRESH_MS_DEFAULT: u64 = 60 * 1000;

impl Default for AdmConfig {
    fn default() -> AdmConfig {
        AdmConfig {
            default_password: default_password_default(),
            option_refresh_ms: option_refresh_ms_default(),
        }
    }
}

fn default_password_default() -> String {
    DEFAULT_PASSWORD_DEFAULT.to_string()
}

fn option_refresh_ms_default() -> u64 {
    OPTION_REFRESH_MS_DEFAULT
}
