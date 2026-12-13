//! # 选项表缓存
//!
//! `adm_option` 是「一个 code 一行」的配置表，登录策略这类**运行期可调**的
//! 参数放在这里，改完不用重启服务。
//!
//! ## 刷新机制
//!
//! 快照存在 `ArcSwapOption<HashMap>` 里，读放大为零（一次原子 load）：
//!
//! 1. **启动加载**：`setup_adm_option_cache` 先同步查一次库，查不到就用代码里的
//!    默认值——不能让「表里还没插行」变成登录不可用。
//! 2. **写后立即刷新**：`AdmOptionSvc` 的 `after_write` 钩子调
//!    [`refresh_adm_option_cache`]，事务提交后全量重建本进程快照。
//! 3. **定时兜底**：按 `[adm] option-refresh-ms` 周期性重建，收敛**其它节点**
//!    写入的改动（本进程写自己的快照是即时的，跨节点要等一个周期）。
//!
//! 为什么不做「跨节点推送」：那要接 NATS（`robotech::cache::local` 的
//! `local-cache` feature 依赖它），为一张几行的小表引入一条消息通道不值当。
//! 登录锁定阈值晚一分钟生效没有业务影响。

use crate::config::get_adm_config;
use crate::mo::adm_option;
use arc_swap::ArcSwapOption;
use robotech::db::get_db_conn;
use sea_orm::EntityTrait;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tracing::{error, info, warn};

/// 登录失败锁定阈值（次数）在 `adm_option` 里的 code
pub const OPTION_LOGIN_FAIL_LIMIT: &str = "login_fail_limit";
/// 登录锁定时长（毫秒）在 `adm_option` 里的 code
pub const OPTION_LOGIN_LOCK_MS: &str = "login_lock_ms";
/// 高危操作口令二次确认：失败次数阈值在 `adm_option` 里的 code
pub const OPTION_VERIFY_PASSWORD_FAIL_LIMIT: &str = "verify_password_fail_limit";
/// 高危操作口令二次确认：失败计数窗口（毫秒）在 `adm_option` 里的 code
pub const OPTION_VERIFY_PASSWORD_WINDOW_MS: &str = "verify_password_window_ms";
/// JWT audience 在 `adm_option` 里的 code
pub const OPTION_JWT_AUD: &str = "jwt_aud";
/// 令牌绝对上限（毫秒）在 `adm_option` 里的 code
pub const OPTION_TOKEN_TTL_MS: &str = "token_ttl_ms";
/// 登录后会话键初值（毫秒）在 `adm_option` 里的 code
pub const OPTION_SESSION_INIT_TTL_MS: &str = "session_init_ttl_ms";
/// 全局同时在线会话上限（条）在 `adm_option` 里的 code
pub const OPTION_MAX_ONLINE_TOTAL: &str = "max_online_total";
/// 单账号同时在线会话上限（条）在 `adm_option` 里的 code
pub const OPTION_MAX_ONLINE_PER_USER: &str = "max_online_per_user";
/// 初始密码生成方式在 `adm_option` 里的 code
pub const OPTION_INIT_PASSWORD_MODE: &str = "init_password_mode";
/// 固定初始口令明文在 `adm_option` 里的 code
pub const OPTION_INIT_PASSWORD_FIXED: &str = "init_password_fixed";
/// 随机初始口令长度在 `adm_option` 里的 code
pub const OPTION_INIT_PASSWORD_LENGTH: &str = "init_password_length";
/// 随机初始口令字符集在 `adm_option` 里的 code
pub const OPTION_INIT_PASSWORD_CHARSET: &str = "init_password_charset";
/// 派生方式截取位数 / 随机尾巴位数在 `adm_option` 里的 code
pub const OPTION_INIT_PASSWORD_SUFFIX_LEN: &str = "init_password_suffix_len";
/// 自定义初始口令模板在 `adm_option` 里的 code
pub const OPTION_INIT_PASSWORD_TEMPLATE: &str = "init_password_template";

/// 登录失败锁定阈值默认值：5 次
pub const DEFAULT_LOGIN_FAIL_LIMIT: i16 = 5;
/// 登录锁定时长默认值：1 小时
pub const DEFAULT_LOGIN_LOCK_MS: u64 = 60 * 60 * 1000;
/// 口令二次确认失败阈值默认值：5 次
pub const DEFAULT_VERIFY_PASSWORD_FAIL_LIMIT: i16 = 5;
/// 口令二次确认失败计数窗口默认值：10 分钟
pub const DEFAULT_VERIFY_PASSWORD_WINDOW_MS: u64 = 10 * 60 * 1000;
/// 默认 audience：与 gatex `[auth] aud` 一致
const DEFAULT_JWT_AUD: &str = "admAuth";
/// 默认令牌绝对上限：12 小时
const DEFAULT_TOKEN_TTL_MS: u64 = 12 * 60 * 60 * 1000;
/// 登录后会话键初值超过这个数就提醒「大概率配大了」（1 小时）
///
/// 不做硬校验：网关的空闲时长可能被运维调大，adm 看不到它，只能提醒一次。
const SESSION_INIT_ALERT_MS: u64 = 60 * 60 * 1000;
/// 默认登录后会话键初值：30 分钟
///
/// **不是空闲时长**，空闲时长只在 gatex 配（它每请求 `EXPIRE`，是唯一生效值）。
/// 这个值只决定「登录成功」到「第一个经过网关验签的请求」之间的宽限：那段窗口里
/// 没有任何续期者，用 12h 会让「登录后就走开」的会话白活 12 小时。
const DEFAULT_SESSION_INIT_TTL_MS: u64 = 30 * 60 * 1000;
/// 全局同时在线会话上限默认值：0 = 不限制
///
/// 默认不限制是刻意的：全局容量取决于网关与后端能扛多少并发，代码里猜一个数字
/// 只会在某个业务高峰把整站登录挡死。真正启用要在「在线用户」页按部署容量设置。
const DEFAULT_MAX_ONLINE_TOTAL: u64 = 0;
/// 单账号同时在线会话上限默认值：5 条
///
/// 超限不拒绝登录，只顶掉该账号最早的那条会话——多设备用户不会被锁在门外，
/// 也挡住了「一个账号在无数台机器上挂着」这种最常见的会话膨胀。
///
/// 取 5 而不是 3：线上存在 `super` 这类被多台节点共用凭证程序化登录的账号，
/// 3 会让这些登录点互相顶号。对这类账号应当用 `adm_user_online_limit` 单独放宽，
/// 默认值本身不必为它们收紧到影响正常多设备使用的程度。
const DEFAULT_MAX_ONLINE_PER_USER: u64 = 5;

/// 选项快照：`code -> value`
static ADM_OPTION_CACHE: ArcSwapOption<HashMap<String, String>> = ArcSwapOption::const_empty();

/// 定时刷新任务是否已启动
///
/// 配置热更新会再次调用 `setup_adm_option_cache`，没有这个标记会重复 spawn，
/// 每个副本都在刷同一份快照，白白放大数据库压力。
static REFRESH_TASK_STARTED: AtomicBool = AtomicBool::new(false);

/// 「登录初值可能配大了」的提醒是否已经打过
///
/// 每次登录都会读这个 getter，不做一次性标记会每个登录都刷一行。
static SESSION_INIT_ALERTED: AtomicBool = AtomicBool::new(false);

/// # 全量重建选项快照
///
/// ## 返回值
/// * `Ok(HashMap<String, String>)` - 重建后的快照
/// * `Err(anyhow::Error)` - 查库失败
pub async fn rebuild_adm_option_cache() -> anyhow::Result<HashMap<String, String>> {
    let db = get_db_conn()?;
    let rows = adm_option::Entity::find().all(db.as_ref()).await?;
    Ok(rows.into_iter().map(|row| (row.code, row.value)).collect())
}

/// # 重建并替换快照
///
/// 查库失败时**保留旧快照**：拿空表覆盖等于把登录策略悄悄改成默认值。
async fn refresh_inner() {
    match rebuild_adm_option_cache().await {
        Ok(cache) => {
            info!("adm option cache refreshed, {} entries", cache.len());
            ADM_OPTION_CACHE.store(Some(Arc::new(cache)));
            // 顺手重载签名密钥：私钥文件被轮换时不用重启进程，下一次签发就生效
            crate::utils::adm_token_utils::rebuild_signing_key();
        }
        Err(e) => error!("refresh adm option cache failed: {e}"),
    }
}

/// # 立即刷新选项快照
///
/// 供 `AdmOptionSvc` 的 `after_write` 钩子调用：钩子的签名是「无参、无返回值」，
/// 所以这里自己查库、自己吞错误（失败只打日志，不能让一次成功的写操作因为
/// 刷新缓存而报错）。
pub async fn refresh_adm_option_cache() {
    refresh_inner().await;
}

/// # 装配选项缓存
///
/// 启动时先同步加载一次，再起定时兜底任务。必须在数据库连接就绪之后调用。
///
/// ## 参数
/// * `changed` - 配置变更信息；`None` 表示首次启动（首次要等加载完成）
///
/// ## 返回值
/// * `Ok(())` - 装配完成
/// * `Err(anyhow::Error)` - 首次加载查库失败
pub async fn setup_adm_option_cache(
    changed: &Option<std::collections::HashMap<String, config::Value>>,
) -> anyhow::Result<()> {
    // 首次启动必须加载成功：没有快照就只能靠默认值，等于配置没生效
    if ADM_OPTION_CACHE.load().is_none() || changed.is_some() {
        let cache = rebuild_adm_option_cache().await?;
        info!("adm option cache loaded, {} entries", cache.len());
        ADM_OPTION_CACHE.store(Some(Arc::new(cache)));
        crate::utils::adm_token_utils::rebuild_signing_key();
    }

    // 定时兜底只起一次；间隔每轮重新读配置，热更新自动生效
    if !REFRESH_TASK_STARTED.swap(true, Ordering::SeqCst) {
        tokio::spawn(async {
            loop {
                let interval_ms = get_adm_config()
                    .map(|cfg| cfg.option_refresh_ms)
                    .unwrap_or(60 * 1000)
                    .max(1000);
                tokio::time::sleep(std::time::Duration::from_millis(interval_ms)).await;
                refresh_inner().await;
            }
        });
    }

    Ok(())
}

/// # 读取选项的原始字符串
///
/// ## 参数
/// * `code` - 选项编码
///
/// ## 返回值
/// * `Some(String)` - 表里配置了该行
/// * `None` - 没配置（调用方用自己的默认值），或快照尚未建立
pub fn get_option(code: &str) -> Option<String> {
    ADM_OPTION_CACHE
        .load()
        .as_ref()
        .and_then(|cache| cache.get(code).cloned())
}

/// # 读取整数形式的选项
///
/// ## 参数
/// * `code` - 选项编码
/// * `default` - 没有配置或配置的不是整数时返回它
///
/// ## 返回值
/// * `i64` - 解析出的值
pub fn get_option_i64(code: &str, default: i64) -> i64 {
    match get_option(code) {
        Some(raw) => match raw.trim().parse::<i64>() {
            Ok(value) => value,
            Err(_) => {
                // 配错了要留痕：否则「阈值怎么不生效」只能靠猜
                warn!("adm_option[{code}] is not an integer: {raw}, fallback to {default}");
                default
            }
        },
        None => default,
    }
}

/// # 登录失败锁定阈值（次数）
///
/// 取 `adm_option.login_fail_limit`，没配置用 [`DEFAULT_LOGIN_FAIL_LIMIT`]。
/// 小于 1 的值按默认处理：0 或负数会让「第一次失败就锁定」变成「永远锁不上」，
/// 都不是配置者的本意。
pub fn get_login_fail_limit() -> i16 {
    let value = get_option_i64(OPTION_LOGIN_FAIL_LIMIT, DEFAULT_LOGIN_FAIL_LIMIT as i64);
    if value < 1 {
        warn!(
            "adm_option[{OPTION_LOGIN_FAIL_LIMIT}]={value} is invalid, fallback to {DEFAULT_LOGIN_FAIL_LIMIT}"
        );
        return DEFAULT_LOGIN_FAIL_LIMIT;
    }
    value.min(i16::MAX as i64) as i16
}

/// # 登录锁定时长（毫秒）
///
/// 取 `adm_option.login_lock_ms`，没配置用 [`DEFAULT_LOGIN_LOCK_MS`]。
pub fn get_login_lock_ms() -> u64 {
    let value = get_option_i64(OPTION_LOGIN_LOCK_MS, DEFAULT_LOGIN_LOCK_MS as i64);
    if value < 1 {
        warn!(
            "adm_option[{OPTION_LOGIN_LOCK_MS}]={value} is invalid, fallback to {DEFAULT_LOGIN_LOCK_MS}"
        );
        return DEFAULT_LOGIN_LOCK_MS;
    }
    value as u64
}

/// # 口令二次确认失败阈值（次数）
///
/// 取 `adm_option.verify_password_fail_limit`，没配置用
/// [`DEFAULT_VERIFY_PASSWORD_FAIL_LIMIT`]。小于 1 的值按默认处理：
/// 0 或负数会让频控失效。
pub fn get_verify_password_fail_limit() -> i16 {
    let value = get_option_i64(
        OPTION_VERIFY_PASSWORD_FAIL_LIMIT,
        DEFAULT_VERIFY_PASSWORD_FAIL_LIMIT as i64,
    );
    if value < 1 {
        warn!(
            "adm_option[{OPTION_VERIFY_PASSWORD_FAIL_LIMIT}]={value} is invalid, fallback to {DEFAULT_VERIFY_PASSWORD_FAIL_LIMIT}"
        );
        return DEFAULT_VERIFY_PASSWORD_FAIL_LIMIT;
    }
    value.min(i16::MAX as i64) as i16
}

/// # 口令二次确认失败计数窗口（毫秒）
///
/// 取 `adm_option.verify_password_window_ms`，没配置用
/// [`DEFAULT_VERIFY_PASSWORD_WINDOW_MS`]。小于 1 的值按默认处理。
pub fn get_verify_password_window_ms() -> u64 {
    let value = get_option_i64(
        OPTION_VERIFY_PASSWORD_WINDOW_MS,
        DEFAULT_VERIFY_PASSWORD_WINDOW_MS as i64,
    );
    if value < 1 {
        warn!(
            "adm_option[{OPTION_VERIFY_PASSWORD_WINDOW_MS}]={value} is invalid, fallback to {DEFAULT_VERIFY_PASSWORD_WINDOW_MS}"
        );
        return DEFAULT_VERIFY_PASSWORD_WINDOW_MS;
    }
    value as u64
}

/// # JWT audience
pub fn get_jwt_aud() -> String {
    get_option(OPTION_JWT_AUD)
        .map(|raw| raw.trim().to_string())
        .filter(|raw| !raw.is_empty())
        .unwrap_or_else(|| DEFAULT_JWT_AUD.to_string())
}

/// # 令牌绝对上限（毫秒）
pub fn get_token_ttl_ms() -> u64 {
    let value = get_option_i64(OPTION_TOKEN_TTL_MS, DEFAULT_TOKEN_TTL_MS as i64);
    if value < 1 {
        warn!(
            "adm_option[{OPTION_TOKEN_TTL_MS}]={value} is invalid, fallback to {DEFAULT_TOKEN_TTL_MS}"
        );
        return DEFAULT_TOKEN_TTL_MS;
    }
    value as u64
}

/// # 登录后会话键初值（毫秒）
///
/// 必须 **≤** gatex 的 `[auth].session-idle-secs`：这个值只在首个网关请求之前
/// 生效，配大了就是一段没有续期者的宽限期（12h 就是这么做出来的）；配小了会让
/// 「登录后一直没发请求」的用户提前掉线。默认与 gatex 的默认 1800s 对齐。
pub fn get_session_init_ttl_ms() -> u64 {
    let value = get_option_i64(
        OPTION_SESSION_INIT_TTL_MS,
        DEFAULT_SESSION_INIT_TTL_MS as i64,
    );
    if value < 1 {
        warn!(
            "adm_option[{OPTION_SESSION_INIT_TTL_MS}]={value} is invalid, fallback to {DEFAULT_SESSION_INIT_TTL_MS}"
        );
        return DEFAULT_SESSION_INIT_TTL_MS;
    }
    // 护栏：这个值必须 ≤ gatex `[auth].session-idle-secs`，但 adm 读不到网关配置，
    // 只能按「超过 1 小时基本不可能是空闲时长」这个常识提醒一次。12h 当初就是这么
    // 溜进来的——没人校验，改完谁也不会察觉。
    if value > SESSION_INIT_ALERT_MS as i64 && !SESSION_INIT_ALERTED.swap(true, Ordering::Relaxed) {
        warn!(
            "adm_option[{OPTION_SESSION_INIT_TTL_MS}]={value}ms 偏大：该值只覆盖「登录到首个\
             网关请求」这段没有续期者的窗口，应 ≤ gatex [auth].session-idle-secs（默认 1800s）"
        );
    }
    value as u64
}

/// # 全局同时在线会话上限
///
/// 取 `adm_option.max_online_total`，没配置用 [`DEFAULT_MAX_ONLINE_TOTAL`]。
/// **0 表示不限制**：这里不像登录失败阈值那样把 0 当非法值，因为「不限制」
/// 正是默认部署形态；负数按不限制处理。
pub fn get_max_online_total() -> u64 {
    let value = get_option_i64(OPTION_MAX_ONLINE_TOTAL, DEFAULT_MAX_ONLINE_TOTAL as i64);
    if value < 0 {
        warn!(
            "adm_option[{OPTION_MAX_ONLINE_TOTAL}]={value} is invalid, fallback to {DEFAULT_MAX_ONLINE_TOTAL}"
        );
        return DEFAULT_MAX_ONLINE_TOTAL;
    }
    value as u64
}

/// # 单账号同时在线会话上限
///
/// 取 `adm_option.max_online_per_user`，没配置用
/// [`DEFAULT_MAX_ONLINE_PER_USER`]。**0 表示不限制**。
pub fn get_max_online_per_user() -> u64 {
    let value = get_option_i64(
        OPTION_MAX_ONLINE_PER_USER,
        DEFAULT_MAX_ONLINE_PER_USER as i64,
    );
    if value < 0 {
        warn!(
            "adm_option[{OPTION_MAX_ONLINE_PER_USER}]={value} is invalid, fallback to {DEFAULT_MAX_ONLINE_PER_USER}"
        );
        return DEFAULT_MAX_ONLINE_PER_USER;
    }
    value as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 快照缺失走默认值；配了值以表为准；非法值回退默认
    ///
    /// 三种情形写成**一个**测试：快照是进程级静态，拆成多个测试会并发改写同一份
    /// 数据，出现「单独跑都过、一起跑偶发失败」。
    #[test]
    fn snapshot_and_fallback() {
        // 没有快照
        assert_eq!(get_option("not-exists"), None);
        assert_eq!(get_option_i64("not-exists", 7), 7);
        assert_eq!(get_login_fail_limit(), DEFAULT_LOGIN_FAIL_LIMIT);
        assert_eq!(get_login_lock_ms(), DEFAULT_LOGIN_LOCK_MS);
        assert_eq!(
            get_verify_password_fail_limit(),
            DEFAULT_VERIFY_PASSWORD_FAIL_LIMIT
        );
        assert_eq!(
            get_verify_password_window_ms(),
            DEFAULT_VERIFY_PASSWORD_WINDOW_MS
        );

        // 表里配了值
        let mut map = HashMap::new();
        map.insert(OPTION_LOGIN_FAIL_LIMIT.to_string(), "3".to_string());
        map.insert(OPTION_LOGIN_LOCK_MS.to_string(), "60000".to_string());
        map.insert(
            OPTION_VERIFY_PASSWORD_FAIL_LIMIT.to_string(),
            "4".to_string(),
        );
        map.insert(
            OPTION_VERIFY_PASSWORD_WINDOW_MS.to_string(),
            "300000".to_string(),
        );
        ADM_OPTION_CACHE.store(Some(Arc::new(map)));
        assert_eq!(get_login_fail_limit(), 3);
        assert_eq!(get_login_lock_ms(), 60_000);
        assert_eq!(get_verify_password_fail_limit(), 4);
        assert_eq!(get_verify_password_window_ms(), 300_000);

        // 配错：非整数、0、负数都要回到默认，不能让阈值失效
        let mut bad = HashMap::new();
        bad.insert(OPTION_LOGIN_FAIL_LIMIT.to_string(), "abc".to_string());
        bad.insert(OPTION_LOGIN_LOCK_MS.to_string(), "0".to_string());
        bad.insert(
            OPTION_VERIFY_PASSWORD_FAIL_LIMIT.to_string(),
            "0".to_string(),
        );
        bad.insert(
            OPTION_VERIFY_PASSWORD_WINDOW_MS.to_string(),
            "-1".to_string(),
        );
        ADM_OPTION_CACHE.store(Some(Arc::new(bad)));
        assert_eq!(get_login_fail_limit(), DEFAULT_LOGIN_FAIL_LIMIT);
        assert_eq!(get_login_lock_ms(), DEFAULT_LOGIN_LOCK_MS);
        assert_eq!(
            get_verify_password_fail_limit(),
            DEFAULT_VERIFY_PASSWORD_FAIL_LIMIT
        );
        assert_eq!(
            get_verify_password_window_ms(),
            DEFAULT_VERIFY_PASSWORD_WINDOW_MS
        );

        // 认证三项随快照走：aud / ttl / 登录初值，非法值回退默认
        let mut auth = HashMap::new();
        auth.insert(OPTION_JWT_AUD.to_string(), "otherAud".to_string());
        auth.insert(OPTION_TOKEN_TTL_MS.to_string(), "60000".to_string());
        auth.insert(OPTION_SESSION_INIT_TTL_MS.to_string(), "120000".to_string());
        ADM_OPTION_CACHE.store(Some(Arc::new(auth.clone())));
        assert_eq!(get_jwt_aud(), "otherAud");
        assert_eq!(get_token_ttl_ms(), 60_000);
        assert_eq!(get_session_init_ttl_ms(), 120_000);

        auth.insert(OPTION_TOKEN_TTL_MS.to_string(), "0".to_string());
        auth.insert(OPTION_SESSION_INIT_TTL_MS.to_string(), "0".to_string());
        ADM_OPTION_CACHE.store(Some(Arc::new(auth)));
        assert_eq!(get_token_ttl_ms(), DEFAULT_TOKEN_TTL_MS);
        assert_eq!(get_session_init_ttl_ms(), DEFAULT_SESSION_INIT_TTL_MS);
        assert_eq!(get_jwt_aud(), "otherAud");

        // 在线数上限：0 是合法值（不限制），负数才回退默认
        let mut online = HashMap::new();
        online.insert(OPTION_MAX_ONLINE_TOTAL.to_string(), "500".to_string());
        online.insert(OPTION_MAX_ONLINE_PER_USER.to_string(), "2".to_string());
        ADM_OPTION_CACHE.store(Some(Arc::new(online.clone())));
        assert_eq!(get_max_online_total(), 500);
        assert_eq!(get_max_online_per_user(), 2);

        online.insert(OPTION_MAX_ONLINE_TOTAL.to_string(), "0".to_string());
        online.insert(OPTION_MAX_ONLINE_PER_USER.to_string(), "-1".to_string());
        ADM_OPTION_CACHE.store(Some(Arc::new(online)));
        assert_eq!(get_max_online_total(), 0);
        assert_eq!(get_max_online_per_user(), DEFAULT_MAX_ONLINE_PER_USER);
    }
}
