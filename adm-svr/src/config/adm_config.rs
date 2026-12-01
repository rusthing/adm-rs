//! # 管理后台业务配置
//!
//! 这里只放**进程级**参数：重置口令默认值、选项缓存的兜底刷新间隔，以及
//! ES512 签名私钥的来源。
//!
//! ## 私钥为什么在配置里而不在 `adm_option` 表里
//!
//! `adm_option` 是业务参数表：会出现在系统参数列表、导出、库备份里。私钥是
//! 基础设施凭据，放在配置侧的**独立文件**里（例如配置中心的 `adm-jwt.toml`，
//! 与 `adm-svr.toml` 分开授权、分开轮换），或者直接指向挂载的密钥文件。
//!
//! 三项都留空也能跑：启动时会自动生成一对 P-521 密钥并写入
//! `jwt-private-key-file`，公钥打到日志、也能从 `GET /adm/auth/public-key` 取。
//!
//! 会话空闲时长**不在这里**：网关每请求 `EXPIRE` 才是唯一生效的空闲时长。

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
#[derive(Serialize, Deserialize, Clone)]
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
    /// ES512 签名私钥：内联 PEM，或指向 PEM 文件的路径
    ///
    /// 生产推荐放进配置中心的独立配置文件（如 `adm-jwt.toml`），和业务配置
    /// 分开授权；留空则看 [`Self::jwt_private_key_file`]，再空就自动生成。
    #[serde(default)]
    pub jwt_private_key: String,
    /// 本机密钥文件路径（相对路径按应用目录解析）
    ///
    /// 默认 `config/adm-jwt.pem`。文件不存在时启动会生成一对并写到这里，
    /// 容器部署请把它挂成持久卷，否则重启就换密钥。
    #[serde(default = "jwt_private_key_file_default")]
    pub jwt_private_key_file: String,
}

/// 默认重置口令
const DEFAULT_PASSWORD_DEFAULT: &str = "123456";
/// 默认选项缓存兜底刷新间隔：60 秒
const OPTION_REFRESH_MS_DEFAULT: u64 = 60 * 1000;
/// 默认私钥文件
const JWT_PRIVATE_KEY_FILE_DEFAULT: &str = "config/adm-jwt.pem";

impl Default for AdmConfig {
    fn default() -> AdmConfig {
        AdmConfig {
            default_password: default_password_default(),
            option_refresh_ms: option_refresh_ms_default(),
            jwt_private_key: String::new(),
            jwt_private_key_file: jwt_private_key_file_default(),
        }
    }
}

fn default_password_default() -> String {
    DEFAULT_PASSWORD_DEFAULT.to_string()
}

fn option_refresh_ms_default() -> u64 {
    OPTION_REFRESH_MS_DEFAULT
}

fn jwt_private_key_file_default() -> String {
    JWT_PRIVATE_KEY_FILE_DEFAULT.to_string()
}

/// 手写 `Debug`：**绝不**把私钥打进日志。配置装配处会打印整个结构体，
/// 派生 Debug 等于把 PEM 抄进日志文件。
impl std::fmt::Debug for AdmConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let key = if self.jwt_private_key.trim().is_empty() {
            "<empty>"
        } else if self.jwt_private_key.trim_start().starts_with("-----BEGIN") {
            "<inline pem>"
        } else {
            "<file path>"
        };
        f.debug_struct("AdmConfig")
            .field("default_password", &"<masked>")
            .field("option_refresh_ms", &self.option_refresh_ms)
            .field("jwt_private_key", &key)
            .field("jwt_private_key_file", &self.jwt_private_key_file)
            .finish()
    }
}
