//! # 登录日志 VO
//!
//! 每次成功登录一行（即一个会话），用于会话审计与异常登录排查；
//! 失败尝试见 `AdmLoginFailLogVo`。

use robotech::macros::vo;

#[vo]
pub struct AdmLoginLogVo {
    /// 主键
    pub id: u64,
    /// 用户 ID
    /// 关联 user；为空表示登录名不存在（失败的尝试也要留痕）
    pub user_id: Option<u64>,
    /// 登录时间戳
    /// @unit ms
    pub login_ms: u64,
    /// 登出时间戳
    /// 为空表示未登出（会话超时或仍在线）
    /// @unit ms
    pub logout_ms: Option<u64>,
    /// 结束原因：logout/replaced/timeout/revoked/expired/migration
    #[builder(default, setter(into))]
    pub logout_reason: Option<String>,
    /// 登录 IP
    /// IPv4 与 IPv6 都存，45 是 IPv6 带内嵌 IPv4 时的最长文本长度（如 ::ffff:192.168.1.10）
    /// @len 1..=45
    /// @check is_ip
    pub login_ip: String,
    /// 创建人 ID
    pub creater_id: u64,
    /// 创建时间戳（毫秒）
    pub create_ms: u64,
    /// 最后修改人 ID
    pub updater_id: u64,
    /// 最后修改时间戳（毫秒）
    pub update_ms: u64,
}

/// 登录日志页所需的最小用户/人员目录。
///
/// 有意不复用完整用户 VO：该接口归登录日志查看权限使用，只提供名称、人员
/// 关联和组织/领域筛选所需字段，不输出手机号、邮箱、证件号、口令等资料。
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmLoginUserDirectoryVo {
    pub users: Vec<AdmLoginUserOptionVo>,
    pub persons: Vec<AdmLoginPersonOptionVo>,
    pub realms: Vec<AdmLoginRealmOptionVo>,
    pub orgs: Vec<AdmLoginOrgOptionVo>,
    pub realm_users: Vec<AdmLoginRealmUserOptionVo>,
    pub realm_orgs: Vec<AdmLoginRealmOrgOptionVo>,
    pub org_users: Vec<AdmLoginOrgUserOptionVo>,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmLoginUserOptionVo {
    pub id: U64,
    pub person_id: Option<U64>,
    pub name: String,
    pub nick_name: Option<String>,
    pub enabled: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmLoginPersonOptionVo {
    pub id: U64,
    pub name: String,
    pub code: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmLoginRealmOptionVo {
    pub id: U64,
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmLoginOrgOptionVo {
    pub id: U64,
    pub name: String,
    pub tree_code: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmLoginRealmUserOptionVo {
    pub realm_id: U64,
    pub user_id: U64,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmLoginRealmOrgOptionVo {
    pub realm_id: U64,
    pub org_id: U64,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmLoginOrgUserOptionVo {
    pub realm_id: U64,
    pub org_id: U64,
    pub user_id: U64,
}
