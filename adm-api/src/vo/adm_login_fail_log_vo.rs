//! # 登录失败日志 VO
//!
//! 每次未成功的登录尝试一行，用于安全审计与异常登录排查。
//! 不返回任何口令摘要；`login_account` 是用户输入的账号标识，可能不存在。

use robotech::macros::vo;

#[vo]
pub struct AdmLoginFailLogVo {
    /// 主键
    pub id: u64,
    /// 已知用户 ID；账号不存在、参数无法解析时为空
    pub user_id: Option<u64>,
    /// 登录时提交的账号标识（登录名 / 手机号 / 邮箱 / 证件号）
    pub login_account: String,
    /// 失败原因代码：bad_credentials / locked / disabled / expired /
    /// ambiguous_account / invalid_request / invalid_json / internal_error
    pub fail_reason: String,
    /// 失败详情（面向用户的公开提示，不含口令与堆栈）
    pub fail_detail: Option<String>,
    /// 登录 IP
    /// @len 1..=45
    /// @check is_ip
    pub login_ip: String,
    /// 登录尝试时间戳
    /// @unit ms
    pub login_ms: u64,
    /// 创建人 ID（匿名登录固定为 0）
    pub creater_id: u64,
    /// 创建时间戳（毫秒）
    pub create_ms: u64,
    /// 最后修改人 ID
    pub updater_id: u64,
    /// 最后修改时间戳（毫秒）
    pub update_ms: u64,
}
