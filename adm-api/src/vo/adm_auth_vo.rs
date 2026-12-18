//! # 认证 VO
//!
//! 登录换回来的令牌与登出结果。这两个结构不挂在实体表上，所以不用 `#[vo]`
//! （那个宏要配套的 `mo::Xxx`），手写保持与其它 Vo 一致的序列化形态：
//! `u64` 走 `u64_serde` 序列化成字符串，避免 JS 丢精度。

use crate::vo::{AdmDashboardVo, AdmNavMenuVo, AdmPermVo, AdmRoleScopeVo, AdmRoleVo, AdmUserVo};
use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;
use utoipa::ToSchema;
use wheel_rs::serde::u64_serde;

/// # 登录结果
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmLoginVo {
    /// 访问令牌（JWT）
    ///
    /// Web 端由登录接口同时写 HttpOnly Cookie，后续请求浏览器自动带上；
    /// 这个字段仍返回给 Unity / 移动 App，它们放 `Authorization: Bearer <token>`。
    pub token: String,
    /// 令牌类型，固定 `Bearer`，配合请求头使用
    pub token_type: String,
    /// 令牌到期时间戳（毫秒）
    ///
    /// 到期后令牌自动失效，前端应在此之前重新登录；服务端不做续期。
    #[serde(with = "u64_serde")]
    pub expire_ms: u64,
    /// 用户 ID
    #[serde(with = "u64_serde")]
    pub user_id: u64,
    /// 登录名
    pub name: String,
    /// 昵称
    pub nick_name: Option<String>,
    /// 账号头像
    ///
    /// 相对路径 `/oss-rs-svr/oss/file/preview/{refid}.{ext}`；为空表示没设头像。
    /// 前端拿它直接当 img 的 src（同源，浏览器自动带登录 Cookie）。
    pub account_avatar: Option<String>,
    /// 是否仍是初始口令
    ///
    /// `true` 时前端应强制跳转改密页面：初始口令是管理员重置出来的，
    /// 不换掉等于谁都能进。
    pub login_pswd_default: bool,
    /// 当前账号是否已设置审核口令
    ///
    /// 仅用于界面上说明「未设置时按登录口令校验」；审核口令为空时后端会自动
    /// 回退校验登录口令，前端不得据此做任何拦截或切换校验对象。
    pub audit_pswd_set: bool,
    /// 本次登录的会话 ID（`adm_login_log.id`）
    ///
    /// 登出时服务端按它回写 `logout_ms`，客户端不需要传，留在响应里是为了排查
    /// 「某个会话什么时候结束的」。
    #[serde(with = "u64_serde")]
    pub login_log_id: u64,
    /// 设备标识（雪花 ID）
    ///
    /// 首次登录由服务端签发，客户端应持久化（Web: localStorage；移动端:
    /// Keychain / Keystore）并在后续登录原样回传。它只用于会话分组，
    /// 不是凭证：拿到它也不能替代令牌。
    #[serde(with = "u64_serde")]
    pub device_id: u64,
}

/// # 登出结果
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmLogoutVo {
    /// 会话结束时间戳（毫秒）
    #[serde(with = "u64_serde")]
    pub logout_ms: u64,
    /// 会话 ID（`adm_login_log.id`）
    #[serde(with = "u64_serde")]
    pub login_log_id: u64,
}

/// # 当前验签公钥
///
/// 网关只拿公钥验签，私钥永远不出 adm。公钥从这里取，粘到 uiam 网关表单的
/// 「验签公钥（SPKI PEM）」里即可；密钥是自动生成的时候，这是唯一的获取途径。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmPublicKeyVo {
    /// 公钥 PEM（SPKI），网关 `[auth].public-key` 直接用这一整段
    pub public_key: String,
    /// 签名算法，固定 `ES512`
    pub algorithm: String,
    /// 私钥来源说明（配置内联 / 文件路径 / 自动生成），仅供运维排查
    pub source: Option<String>,
}

/// # 审核口令校验实际使用的口令类型
///
/// 审核口令（`adm_user.audit_pswd`）为空时，服务端回退校验登录口令
/// （`adm_user.login_pswd`）；具体比哪一份由服务端决定，客户端只读结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AdmVerifyPswdKind {
    /// 已设置审核口令：校验的是 `audit_pswd`
    Audit,
    /// 未设置审核口令：校验的是 `login_pswd`
    Login,
}

/// # 审核口令校验结果
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmVerifyAuditPasswordVo {
    /// 本次实际校验的口令类型
    ///
    /// `audit` = 审核口令；`login` = 审核口令为空，回退校验登录口令。
    /// 仅供前端提示文案使用，不参与任何判定。
    pub pswd_kind: AdmVerifyPswdKind,
}

/// # 当前用户聚合信息
///
/// `/adm/auth/me` 的响应：一次把「我是谁、我的角色、我的权限、我的菜单」拿全，
/// 前端不再需要自己拼 role-user / role-menu / role-perm 三次查询。
///
/// 只包含启用状态的角色、权限与可见菜单，按角色并集去重。
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmMeVo {
    /// 当前用户资料（不含三套口令与盐值）
    pub user: AdmUserVo,
    /// 当前账号是否已设置审核口令
    ///
    /// 为空表示没设置：高危操作校验审核口令时，服务端会自动回退校验登录口令。
    /// 个人中心只拿它决定「已设置 / 未设置」的提示文案。
    pub audit_pswd_set: bool,
    /// 当前账号是否已设置支付口令
    ///
    /// 支付口令与登录 / 审核口令相互独立，没有回退规则；为空即「未设置」。
    pub pay_pswd_set: bool,
    /// 当前用户绑定的角色（仅启用的角色）
    pub roles: Vec<AdmRoleVo>,
    /// 当前用户拥有的权限（仅启用的权限，按角色并集去重）
    pub perms: Vec<AdmPermVo>,
    /// 当前用户可见的菜单（仅启用的可见菜单，按 `treeCode` 升序）
    ///
    /// 引用行的来源信息已并到行内（`refAppCode` / `refAppHomeUrl`）；来源停用、
    /// 隐藏或删除的行在这里整行缺席，前端不需要再做「点进去会不会 404」的判断。
    pub menus: Vec<AdmNavMenuVo>,
    /// 权限 URN 列表
    ///
    /// 与 `perms` 的内容重复，单独给出是为了前端按前缀匹配时不用再 map 一次。
    pub perm_urns: Vec<String>,
    /// 当前用户的角色可见范围（领域 / 组织 / 应用三条轴）
    ///
    /// 三张 `adm_role_*_scope` 表合并下发；后端在 DAO 层按此范围强制过滤。
    /// 领域/组织未配置表示不限制；有菜单应用按角色菜单推导，无菜单应用读取手工绑定。
    pub scopes: Vec<AdmRoleScopeVo>,
    /// 当前生效的首页配置
    ///
    /// 多角色按角色 `sort_order` 取第一份启用配置；都没有时回落全局模板。
    /// 已按 widget 的 `permUrn` 过滤，停用的 widget 不下发。
    pub dashboard: Option<AdmDashboardVo>,
}
