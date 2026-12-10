//! # 登录失败日志 DTO
//!
//! 失败日志只由认证流程在服务端写入，不开放新增 / 修改接口。
//! 这里保留查询条件生成所需的最小 DTO；不包含口令字段。

use robotech::macros::crud_dto;

#[crud_dto]
pub struct AdmLoginFailLogDto {
    /// 已知用户 ID；账号不存在时为空
    pub user_id: Option<u64>,
    /// 登录时提交的账号标识
    /// @len 0..=50
    pub login_account: String,
    /// 失败原因代码
    /// @len 1..=32
    pub fail_reason: String,
    /// 失败详情
    /// @len 0..=255
    pub fail_detail: Option<String>,
    /// 登录 IP
    /// @len 1..=45
    /// @check is_ip
    pub login_ip: String,
    /// 登录尝试时间戳
    /// @unit ms
    pub login_ms: u64,
}
