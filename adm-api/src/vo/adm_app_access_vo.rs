//! 应用认证状态 VO。所有结构均不含秘密或密文。

use robotech::api::U64;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmAppAuthStatusVo {
    pub app_id: U64,
    pub app_code: String,
    pub adapter: String,
    pub open_mode: String,
    pub personal_enabled: bool,
    pub shared_enabled: bool,
    pub allow_shared_fallback: bool,
    pub config_json: Option<String>,
    pub shared_configured: bool,
    pub shared_username: Option<String>,
    pub shared_last_test_status: Option<String>,
    pub shared_last_test_message: Option<String>,
    pub shared_last_test_ms: Option<U64>,
    pub personal_configured: bool,
    pub personal_username: Option<String>,
    pub personal_last_test_status: Option<String>,
    pub personal_last_test_message: Option<String>,
    pub personal_last_test_ms: Option<U64>,
    /// 全局策略代次，仅用于网关缓存失效；不是个人写入的乐观锁。
    pub credential_version: U64,
    /// 当前共享凭证行 ID；未创建时为 0。仅管理端返回。
    pub shared_credential_id: U64,
    /// 当前共享凭证行版本；未创建时为 0。仅管理端返回。
    pub shared_credential_version: U64,
    /// 当前登录用户的个人凭证行 ID；未创建时为 0。
    pub personal_credential_id: U64,
    /// 当前登录用户的个人凭证行版本；未创建时为 0。
    pub personal_credential_version: U64,
}

/// `GET /adm/my/app-access` 的两种 `extra`：
/// 普通查询返回当前应用状态；`legacy=1|true` 返回本人遗留凭证数组。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum AdmMyAppAccessData {
    Status(AdmAppAuthStatusVo),
    Legacy(Vec<AdmLegacyPersonalCredentialVo>),
}

/// 本人遗留凭证的最小清理信息。用于应用停用、授权撤销或目录不可见时
/// 重新取得删除乐观锁基线；不包含共享策略、共享用户名或任何秘密。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmLegacyPersonalCredentialVo {
    pub app_id: U64,
    pub app_code: String,
    pub app_name: String,
    pub personal_credential_id: U64,
    pub personal_credential_version: U64,
    /// 记录是否启用；禁用行不再用于解析，但仍可能需要用户彻底删除。
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmCredentialTestVo {
    /// success / bad_credentials / unavailable / mfa_required / unsupported / invalid_config
    pub status: String,
    /// 面向管理员的脱敏说明，不含上游响应正文和秘密
    pub message: String,
}

/// 路由发布前的应用绑定状态；不含入口地址、凭证或用户信息。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmAppBindingVo {
    pub app_code: String,
    pub exists: bool,
    pub enabled: bool,
    pub adapter: Option<String>,
    pub open_mode: Option<String>,
}

/// 仅用于 gatex 内部响应，不返回浏览器。
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdmResolvedCredentialVo {
    pub app_code: String,
    pub adapter: String,
    pub open_mode: String,
    pub owner: String,
    pub username: Option<String>,
    /// 解密后的上游秘密，仅经 HMAC 认证的服务间通道返回；
    /// 部署必须限制内网访问并启用 TLS，禁止写日志或返回浏览器。
    pub secret: String,
    pub config_json: Option<String>,
    pub allow_shared_fallback: bool,
    pub credential_version: u64,
}

impl std::fmt::Debug for AdmResolvedCredentialVo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdmResolvedCredentialVo")
            .field("app_code", &self.app_code)
            .field("adapter", &self.adapter)
            .field("owner", &self.owner)
            .field("username", &self.username)
            .field("secret_configured", &!self.secret.is_empty())
            .field("credential_version", &self.credential_version)
            .finish_non_exhaustive()
    }
}
