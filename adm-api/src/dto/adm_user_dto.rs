//! # 用户（账号） DTO
//!
//! 回答「哪个标识能登进哪个账号」：登录名、登录用手机/邮箱、实名信息（姓名 + 身份证）、三套密码、锁定状态
//! 实名信息与核验位放在本表：登录时的实名校验以账号为单位，person 只存人员档案、不记核验状态
//!
//! 校验标签：`@len` / `@range` 是结构约束，`@check is_xxx` 调
//! `wheel_rs::regex_utils` 的谓词做语义校验（能带校验位），`@unit` 只是单位说明。

use robotech::macros::crud_dto;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[crud_dto]
pub struct AdmUserDto {
    /// 人员 ID
    /// 关联 person，一个自然人可挂多个账号
    /// 为空表示纯账号（外部认证、系统账号、机器人），不关联人员档案
    /// @values
    pub person_id: Option<u64>,
    /// 用户编码类型 ID
    /// 关联 user_code_type；为空表示该用户没有工号/学号
    /// @values
    pub code_type_id: Option<u64>,
    /// 编码
    /// 工号、学号等业务编号，含义由 code_type_id 决定
    /// (code_type_id, code) 唯一（AK）
    /// @len 1..=50
    /// @check is_code
    pub code: Option<String>,
    /// 登录名
    /// 登录时输入的唯一标识，全局唯一（AK）；手机号另有唯一约束（见 mobile），邮箱没有
    /// 2~32 位；允许 Unicode（旧 ADM 的中文姓名登录名要原样迁入）
    /// @len 2..=32
    pub name: String,
    /// 昵称
    /// 展示用，允许重复，不做唯一约束
    /// @len 0..=50
    pub nick_name: Option<String>,
    /// 账号头像
    /// 本系统上传的头像，存相对路径 `/oss-rs-svr/oss/file/preview/{refid}.{ext}`
    /// 前端渲染时直接当 img 的 src 用（同源带 Cookie，网关按登录态放行）
    /// 为空表示没设头像，界面回落到昵称/登录名首字
    /// @len 0..=500
    pub account_avatar: Option<String>,
    /// 微信头像
    /// 微信登录/绑定带回来的第三方头像 URL，原样保存，不落本系统存储
    /// 只做展示留存，不参与账号头像的选择
    /// @len 0..=500
    pub wx_avatar: Option<String>,
    /// QQ 头像
    /// QQ 登录/绑定带回来的第三方头像 URL，原样保存
    /// @len 0..=500
    pub qq_avatar: Option<String>,
    /// 钉钉头像
    /// 钉钉登录/绑定带回来的第三方头像 URL，原样保存
    /// @len 0..=500
    pub dd_avatar: Option<String>,
    /// 手机号（登录用）
    /// 全局唯一（AK）：一个手机号只能定位一个账号
    /// 与 person.mobile 的语义不同，后者是人员档案上的联系方式
    /// 入库前请去掉 +86 与分隔符
    /// @len 11..=11
    /// @check is_mobile_cn
    pub mobile: Option<String>,
    /// 手机号是否已验证
    /// true 表示该手机号通过短信验证码校验；注册后未验证也能登录，但改密/支付等敏感操作要求已验
    /// 未验证记 false，不用 NULL：三态的「不知道是否验证过」没有业务含义
    #[db_default]
    pub mobile_verified: bool,
    /// 邮箱（登录用）
    /// 全局唯一（AK）：一个邮箱只能定位到一个账号，可用于邮箱登录与找回密码
    /// 与 person.email 的语义不同，后者是人员档案上的联系方式，两者各自唯一、互不覆盖
    /// @len 0..=50
    /// @check is_email
    pub email: Option<String>,
    /// 邮箱是否已验证
    /// true 表示该邮箱通过验证链接校验，可用于找回密码与接收通知
    /// 未验证记 false，不用 NULL：三态没有业务含义
    #[db_default]
    pub email_verified: bool,
    /// 身份证号（登录实名用）
    /// 可空：手机号注册的账号可以先不填；一经填写就全局唯一（AK），一个身份证只能绑一个账号
    /// 空值不参与唯一去重（PostgreSQL 的 AK 不约束 NULL），所以「未实名的账号」不会互相冲突
    /// 人员档案上的同一份数据见 person.id_card，由实名核验流程保证一致
    /// 18 位，末位可为 X
    /// @len 18..=18
    /// @check is_id_card_cn
    pub id_card: Option<String>,
    /// 真实姓名（登录实名用）
    /// 可空：与 id_card 配对，未实名的账号两列都为空；填了一列就必须填另一列
    /// 与 person.name 是同一份事实的两处记录，实名核验流程在一个事务里同时写两处，不要只写一边
    /// 长度 200 与 person.name 对齐，容纳少数民族长姓名；不挂 is_chinese_name：外籍与少数民族姓名允许非汉字
    /// @len 1..=200
    pub real_name: Option<String>,
    /// 是否已验证实名
    /// true 表示姓名（real_name）与身份证号（id_card）这一组已通过实名核验
    /// 核验对象是两列的组合，单独一列没有意义：real_name / id_card 未填时本列只能为 false
    /// 登录时若要求「实名后才能操作」，判这一列
    #[db_default]
    pub real_name_verified: bool,
    /// 登录密码
    /// (小写(SM3(小写(SM3(密码明文))+小写(密码组合码))))
    /// 固定 64 位小写十六进制（SM3 输出 32 字节）
    /// 注意：
    /// 1. 计算方法中的密码在前端传过来时推荐先进行 sm3 序列化，以避免在密码传递过程中使用明码被截获
    /// 2. 密码组合码在生成密码时随机生成并保存下来，和密码组合起来使用，增加破解的难度
    /// @len 64..=64
    /// @secret
    pub login_pswd: String,
    /// 登录密码组合码
    /// 与密码组合加密用，详见登录密码备注
    /// 6 位随机串；兼容旧 ADM 的 5 位组合码
    /// @len 5..=6
    /// @secret
    pub login_pswd_salt: String,
    /// 登录密码是否默认密码
    /// true 表示仍是初始密码，前端应强制修改后才能继续操作
    #[db_default]
    pub login_pswd_default: bool,
    /// 审核密码
    /// (小写(SM3(小写(SM3(密码明文))+小写(密码组合码))))
    /// 固定 64 位小写十六进制（SM3 输出 32 字节）
    /// 可为空：启用审核功能前不设置，新建用户时留空即可
    /// @len 0..=64
    /// @secret
    pub audit_pswd: String,
    /// 审核密码组合码
    /// 与密码组合加密用，详见审核密码备注
    /// 6 位随机串；审核密码为空时同样留空
    /// @len 0..=6
    /// @secret
    pub audit_pswd_salt: String,
    /// 支付密码
    /// (小写(SM3(小写(SM3(密码明文))+小写(密码组合码))))
    /// 固定 64 位小写十六进制（SM3 输出 32 字节）
    /// 可为空：启用支付功能前不设置，新建用户时留空即可
    /// @len 0..=64
    /// @secret
    pub pay_pswd: String,
    /// 支付密码组合码
    /// 与密码组合加密用，详见支付密码备注
    /// 6 位随机串；支付密码为空时同样留空
    /// @len 0..=6
    /// @secret
    pub pay_pswd_salt: String,
    /// 过期时间戳
    /// 账户到期时间；定时任务扫描到已过期时把 enabled 置 false
    /// 与 locked 的区别：locked 是安全策略或人工解锁判定的锁定状态，expire_ms 是到期自动停用
    /// @unit ms
    pub expire_ms: Option<u64>,
    /// 会话硬上限（毫秒）
    /// 该账号登录后令牌的绝对有效期；为空跟随全局 `token_ttl_ms`（默认 12h）
    /// 与 expire_ms 的区别：expire_ms 是账号到期停用，session_ttl_ms 是单条会话的存活上限
    /// @unit ms
    pub session_ttl_ms: Option<u64>,
    /// 空闲超时（毫秒）
    /// 该账号多久不操作即掉线；为空跟随全局网关 `session-idle-secs`（默认 30 分钟）
    /// @unit ms
    pub session_idle_ms: Option<u64>,
    /// 是否锁定
    /// true 表示账号已被锁定，登录会被拒绝；由登录失败次数达到阈值自动置位，管理端只能手工解锁、不能手工锁定
    /// 与 enabled 的关系：enabled=false 时账号整体不可登录，locked 用于展示与登录判定
    #[db_default]
    pub locked: bool,
    /// 登录失败次数
    /// 登录成功后清零；达到阈值时把 locked 置 true 并写入 lock_until_ms
    /// @range 0..=100
    #[db_default]
    pub fail_count: i16,
    /// 锁定到期时间戳
    /// 为空表示永久锁，需管理员手工解锁；有值且已过期时下次登录自动解锁并把 locked 恢复为 false
    /// @unit ms
    pub lock_until_ms: Option<u64>,
    /// 最近登录时间戳
    /// 只记录成功登录，失败尝试见 login_log
    /// @unit ms
    pub last_login_ms: Option<u64>,
    /// 备注
    /// @len 0..=50
    pub remark: Option<String>,
    /// 是否启用
    /// false 时不可再被选择，不参与鉴权与菜单渲染，历史数据与关联全部保留
    /// 与删除的区别：删除是物理删除（外键 restrict 会挡住），停用只影响后续使用
    #[db_default]
    pub enabled: bool,
}

/// # 手工解锁请求
///
/// 管理端只允许手工解锁、不允许手工锁定：锁定只能由登录失败次数达到阈值触发。
/// 解锁原因必填，并回填到 `adm_lock_log.unlock_reason`。
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmUserUnlockDto {
    /// 解锁原因
    /// @len 1..=100
    pub unlock_reason: String,
}

/// # 账号专属会话有效期请求
///
/// 两个字段均为 `Option<u64>`：传 `null`（或不传）= 清空该覆盖、回落全局默认；
/// 传正整数毫秒 = 该账号单独指定。这是专用接口手写反序列化，`null` 显式置空——
/// 通用 CRUD 的可空数值列会把 `null` 抹平成「未传」，做不到置空。
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmUserSessionTtlDto {
    /// 会话硬上限（毫秒）；null = 跟随全局 `token_ttl_ms`
    pub session_ttl_ms: Option<u64>,
    /// 空闲超时（毫秒）；null = 跟随全局网关 `session-idle-secs`
    pub session_idle_ms: Option<u64>,
}
