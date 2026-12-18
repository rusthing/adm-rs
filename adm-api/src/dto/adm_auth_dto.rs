//! # 认证 DTO
//!
//! 登录只有一条写请求，不挂在某张实体表上，所以不走 `#[crud_dto]`——那是给
//! 「一张表一套 CRUD」用的，这里手写反而更清楚。
//!
//! ## 校验只在 server feature 下启用
//!
//! `validator` 只在 `server` feature 下是依赖，而 `adm-api-client` 用的是无
//! feature 的版本。这里借 `#[cfg_attr(feature = "server", derive(validator::Validate))]`
//! 与字段级 `#[cfg_attr(feature = "server", validate(...))]` 门控，一处定义同时
//! 服务两端，避免手写两份结构体后字段漂移。

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// # 登录请求
///
/// ## 口令的传递约定
///
/// `login_pswd` **不是明文**，是前端已经算过一次的 `SM3(明文)`（64 位十六进制）。
/// 服务端再拼上该账号的密码组合码做第二次 SM3 后与库里的值比对：
///
/// ```text
/// 库里存的 = SM3( 小写(SM3(明文)) + 小写(密码组合码) )
/// ```
///
/// 这样明文与「一次摘要」都不会落库：拿到库里的值也登不进来。
///
/// ## 为什么不校验 `login_pswd` 的格式
///
/// 登录是「拿已有的口令来换令牌」，不是「设置新口令」。加大小写/字符种类要求
/// 只会把历史口令挡在门外，还顺手把口令规则告诉了攻击者。这里只限长度。
#[cfg_attr(feature = "server", derive(validator::Validate))]
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmLoginDto {
    /// 账号标识
    ///
    /// 可以是登录名、手机号、邮箱或身份证号中的任意一个：四列各有唯一约束，
    /// 命中多个账号时服务端会拒绝，让用户改用登录名。
    #[serde(default)]
    #[cfg_attr(feature = "server", validate(length(min = 1, max = 50)))]
    pub account: String,
    /// 口令的一次摘要
    ///
    /// 前端 `SM3(明文)` 的十六进制结果，定长 64。传明文会因长度不符被拒，
    /// 这也提醒调用方「别把明文发过来」。
    #[serde(default)]
    #[cfg_attr(feature = "server", validate(length(min = 64, max = 64)))]
    pub login_pswd: String,
    /// 设备标识（雪花 ID 的字符串形式）
    ///
    /// 客户端首次登录时为空，服务端签发一个并随登录结果返回；之后原样回传。
    /// 只用于会话分组：同一用户同一设备再登录会顶掉该设备自己的旧会话，
    /// 不同设备（手机 / 电脑）各算各的，登录 IP 不参与顶号。
    /// 传空或不传时按「老客户端」处理——不顶任何会话，避免升级期间误杀。
    #[serde(default)]
    pub device_id: Option<String>,
    /// 客户端类型：`web` / `ios` / `android` / `pc` / `other`
    ///
    /// 缺省按 `web` 记录；未知值归为 `other`，只影响审计与统计，不参与顶号。
    #[serde(default)]
    pub client_type: Option<String>,
}

/// # 修改口令请求
///
/// 个人中心专用。与 `PUT /adm/user` 的区别：
/// * 只改当前登录人自己的登录口令，不接受 `id` 参数
/// * 必须提供旧口令，防止令牌被借用后直接换掉口令
/// * 不改审核 / 支付口令
///
/// `old_pswd` 与 `new_pswd` 都是前端算好的一次摘要 `SM3(明文)`。
#[cfg_attr(feature = "server", derive(validator::Validate))]
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmChangePasswordDto {
    /// 旧口令的一次摘要
    #[serde(default)]
    #[cfg_attr(feature = "server", validate(length(min = 64, max = 64)))]
    pub old_pswd: String,
    /// 新口令的一次摘要
    #[serde(default)]
    #[cfg_attr(feature = "server", validate(length(min = 64, max = 64)))]
    pub new_pswd: String,
}

/// # 修改审核 / 支付口令请求
///
/// 个人中心自助设置，只动当前登录人自己的那一套：
/// * `login_pswd` 是**登录口令**的一次摘要，用来确认是本人；不会用它去改登录口令；
/// * `new_pswd` 是目标口令的一次摘要，传空（不传 / 空串）表示清空：
///   审核口令清空后高危校验回退登录口令，支付口令清空即「未设置」。
///
/// 与 `PUT /adm/user` 的区别：不接受 `id`，不需要管理权限，但必须验证登录口令。
#[cfg_attr(feature = "server", derive(validator::Validate))]
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmChangeAuxPasswordDto {
    /// 当前登录口令的一次摘要，用于确认操作人是本人
    #[serde(default)]
    #[cfg_attr(feature = "server", validate(length(min = 64, max = 64)))]
    pub login_pswd: String,
    /// 目标口令的一次摘要；`None` / 空串表示清空
    #[serde(default)]
    pub new_pswd: Option<String>,
}

/// # 校验当前用户口令请求
///
/// 高危操作前的二次确认。身份来自请求令牌，**不在请求体里传账号**；
/// `login_pswd` 与登录 / 修改口令同一套约定，是前端算好的 `SM3(明文)`，
/// 不是明文，也不是服务端存的二次摘要。
///
/// 这条路径只做口令比对：不累加 `adm_user.fail_count`、不写 `adm_lock_log`、
/// 不创建 `adm_login_log`、不签发或刷新令牌。
#[cfg_attr(feature = "server", derive(validator::Validate))]
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmVerifyPasswordDto {
    /// 当前用户口令的一次摘要：`SM3(明文)` 的十六进制结果，定长 64
    #[serde(default)]
    #[cfg_attr(feature = "server", validate(length(min = 64, max = 64)))]
    pub login_pswd: String,
}

/// # 校验当前用户审核口令请求
///
/// 与登录口令校验同一条处理规则，但比对的是用户表里的审核口令 `audit_pswd`。
/// 适用于删除、发布、改权限等需要「审核」语义的高危操作。
#[cfg_attr(feature = "server", derive(validator::Validate))]
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmVerifyAuditPasswordDto {
    /// 审核口令的一次摘要：`SM3(明文)` 的十六进制结果，定长 64
    #[serde(default)]
    #[cfg_attr(feature = "server", validate(length(min = 64, max = 64)))]
    pub audit_pswd: String,
}
