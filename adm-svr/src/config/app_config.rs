use crate::config::AdmConfig;
use arc_swap::ArcSwapOption;
use config::Value;
use idworker::IdWorkerConfig;
use robotech::cfg::CfgError;
use robotech::db::DbConnConfig;
use robotech::redis::RedisConfig;
use robotech::web::WebServerConfig;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;
use tracing::info;

/// # 全局应用配置
///
/// 使用 `ArcSwapOption` 保存，支持配置热更新时的无锁替换。
static APP_CONFIG: ArcSwapOption<AppConfig> = ArcSwapOption::const_empty();

/// # 获取全局应用配置
///
/// ## 返回值
/// * `Ok(Arc<AppConfig>)` - 应用配置的只读引用
/// * `Err(CfgError)` - 应用配置尚未初始化
pub fn get_app_config() -> Result<Arc<AppConfig>, CfgError> {
    APP_CONFIG
        .load_full()
        .ok_or(CfgError::NotInit("AppConfig not initialized".to_string()))
}

/// # 初始化全局应用配置
///
/// ## 参数
/// * `app_config` - 应用配置
/// * `changed` - 配置变更信息（应用配置为根配置，变更时整体替换，此处仅保留签名一致）
pub fn setup_app_config(app_config: AppConfig, _changed: &Option<HashMap<String, Value>>) {
    info!("setup app config...");
    APP_CONFIG.store(Some(Arc::new(app_config)));
}

/// # 配置文件结构
///
/// 字段名与配置文件里的配置段一一对应（`rename_all = "kebab-case"`）。
/// 除 `db` 外都有默认值，最小可用配置只需要一段 `[db]`。
#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "kebab-case")]
pub struct AppConfig {
    /// 运行环境（dev / test / prod）
    ///
    /// 由配置文件根节点的 `profile` 读取，也可以用环境变量 `APP_PROFILE` 覆盖。
    /// 缺省视为 `prod`：没有显式声明环境时按最严格的口径处理。
    #[serde(default)]
    pub profile: Option<String>,
    /// 数据库
    pub db: DbConnConfig,
    /// Web服务器
    #[serde(default = "WebServerConfig::default")]
    pub web: WebServerConfig,
    /// 分布式ID生成器
    #[serde(default = "IdWorkerConfig::default")]
    pub id_worker: IdWorkerConfig,
    /// Redis（骨架阶段只装配连接，尚未承载业务缓存）
    pub redis: RedisConfig,
    /// 管理后台业务配置
    #[serde(default = "AdmConfig::default")]
    pub adm: AdmConfig,
    /// 认证开关
    #[serde(default = "AuthConfig::default")]
    pub auth: AuthConfig,
}

/// # 认证开关
///
/// 对应配置文件中的 `[auth]` 配置段。开发环境可以整体关闭登录校验，
/// 但只在 `profile = dev` 时生效；生产环境写 `dev-bypass = true` 会直接启动失败。
#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "kebab-case")]
pub struct AuthConfig {
    /// 开发环境免登录
    ///
    /// 为 `true` 且 `profile = dev` 时，业务接口不再要求 Bearer 令牌，
    /// 当前用户固定为系统账号 `user_id = 0`。其它环境为 `true` 时启动报错。
    #[serde(default)]
    pub dev_bypass: bool,
    /// 是否给会话 Cookie 加 `Secure`
    ///
    /// 默认 `true`：生产环境只走 HTTPS 时，浏览器只在加密连接上保存/回传 Cookie。
    /// 部署在纯 HTTP 入口（如内网 `http://host:port`）时必须显式配成 `false`，
    /// 否则浏览器不会保存登录 Cookie，表现为「登录成功但一调接口就 401」。
    #[serde(default = "cookie_secure_default")]
    pub cookie_secure: bool,
    /// 接口级授权（authz）模式，见 [`AuthzMode`]；默认 `off`，行为与此前完全一致
    #[serde(default)]
    pub authz: AuthzMode,
    /// 权限快照 Redis key 前缀，默认 `adm:authz`；必须与 gatex 的
    /// `auth.authz-key-prefix` 完全一致。key 规则见 gatex 仓库
    /// `doc/authz-snapshot-contract.md`。
    #[serde(default = "authz_key_prefix_default")]
    pub authz_key_prefix: String,
    /// 权限快照版本键 TTL（秒），默认 7 天；用于限制历史快照占用的内存。
    #[serde(default = "authz_snapshot_ttl_secs_default")]
    pub authz_snapshot_ttl_secs: u64,
    /// 路由访问策略声明目录；启动时若配置则导入其中全部 `*.yaml`。
    ///
    /// 目录里每个服务一份文件（`adm-svr.yaml`、`jobx-svr.yaml` ...），
    /// 格式见 `doc/路由访问策略声明.md`。未配置时只能通过管理面手动导入。
    #[serde(default)]
    pub route_policy_dir: Option<String>,
}

/// # 接口级授权模式
///
/// 判定规则：请求 URN（`METHOD` + 路由模板）在权限点总表里、却不在当前用户
/// 启用中的权限集合里 →
///
/// | 模式 | 行为 |
/// |---|---|
/// | `off` | 不判，`require_auth` 只做身份与数据范围 |
/// | `audit` | 记一条 `warn` 日志后放行，用来在切 `enforce` 前核对会拦到谁 |
/// | `enforce` | HTTP 403 + `ADM00011` |
///
/// 不在总表里的路径（登录、`/me` 等认证豁免接口）任何模式下都放行。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthzMode {
    /// 不判
    #[default]
    Off,
    /// 只记日志
    Audit,
    /// 拒绝
    Enforce,
}

fn cookie_secure_default() -> bool {
    true
}

fn authz_key_prefix_default() -> String {
    "adm:authz".to_string()
}

fn authz_snapshot_ttl_secs_default() -> u64 {
    7 * 24 * 60 * 60
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            dev_bypass: false,
            cookie_secure: cookie_secure_default(),
            authz: AuthzMode::Off,
            authz_key_prefix: authz_key_prefix_default(),
            authz_snapshot_ttl_secs: authz_snapshot_ttl_secs_default(),
            route_policy_dir: None,
        }
    }
}

impl AppConfig {
    /// 运行环境名；没有配置 profile 时按 `prod` 处理。
    pub fn profile_name(&self) -> &str {
        self.profile.as_deref().unwrap_or("prod")
    }

    /// 是否开发环境。
    pub fn is_dev(&self) -> bool {
        self.profile_name() == "dev"
    }

    /// 是否启用「开发环境免登录」。
    pub fn dev_bypass_enabled(&self) -> bool {
        self.is_dev() && self.auth.dev_bypass
    }
}

/// # 当前是否处于开发环境免登录
///
/// 供鉴权中间件与处理器判断；配置尚未初始化时按「不绕过」处理。
pub fn dev_bypass_enabled() -> bool {
    get_app_config()
        .map(|config| config.dev_bypass_enabled())
        .unwrap_or(false)
}

/// # 当前接口级授权模式
///
/// 配置尚未初始化时按 `off` 处理（此时也没有请求能进来）。
pub fn authz_mode() -> AuthzMode {
    get_app_config()
        .map(|config| config.auth.authz)
        .unwrap_or(AuthzMode::Off)
}

/// # 启动期认证配置校验（不依赖数据库）
///
/// 非 dev 开免登录等于让人直接伪造身份，必须在碰数据库之前就拦住。
///
/// 私钥**不在这里**校验：它可以是空的，启动时会自动生成一对（见
/// [`crate::utils::adm_jwt_key`]），公钥从日志或 `GET /adm/auth/public-key` 取。
pub fn validate_auth_config(config: &AppConfig) -> Result<(), String> {
    if !config.is_dev() && config.auth.dev_bypass {
        return Err(format!(
            "profile={} 时不允许开启 auth.dev-bypass：免登录只在 dev 环境可用",
            config.profile_name()
        ));
    }
    Ok(())
}
