//! 应用访问认证写入 DTO。
//!
//! 秘密字段只存在于写入请求；读取统一走状态 VO，禁止把密文或明文回传。
//! `secret` 为空表示保留已存秘密，`clear_secret=true` 才会显式清除。
//!
//! 校验只在 `server` feature 下启用：`validator` 是可选依赖，用
//! `cfg_attr(feature = "server", derive(validator::Validate))` 与字段级
//! `cfg_attr(feature = "server", validate(...))` 门控；客户端版本（无 feature）
//! 与客户端版本复用同一份字段定义。

use robotech::api::U64;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// # 应用认证配置保存请求
#[cfg_attr(feature = "server", derive(validator::Validate))]
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmAppAuthConfigSaveDto {
    /// 适配器编码
    /// @len 1..=32
    #[cfg_attr(feature = "server", validate(length(min = 1, max = 32)))]
    pub adapter: String,
    /// iframe / external
    /// @len 1..=16
    #[cfg_attr(feature = "server", validate(length(min = 1, max = 16)))]
    pub open_mode: String,
    pub personal_enabled: bool,
    pub shared_enabled: bool,
    pub allow_shared_fallback: bool,
    /// 非敏感 JSON 参数；不得包含密码、token、Cookie
    pub config_json: Option<String>,
}

/// # 共享凭证保存请求
#[cfg_attr(feature = "server", derive(validator::Validate))]
#[derive(Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmSharedCredentialSaveDto {
    /// @len 0..=200
    #[cfg_attr(feature = "server", validate(length(max = 200)))]
    pub username: Option<String>,
    /// 密码/token；留空保留原值
    /// @len 0..=4096
    #[cfg_attr(feature = "server", validate(length(max = 4096)))]
    pub secret: Option<String>,
    /// 页面读取到的凭证行 ID；未创建时为 "0"。与行版本一起防止删除后重建的 ABA。
    /// 服务端要求必填；Option 仅用于把缺字段转换为“请刷新”的业务冲突。
    pub expected_credential_id: Option<U64>,
    /// 页面读取到的当前共享凭证行版本（不是全局策略版本）。
    pub expected_credential_version: Option<U64>,
    /// 显式清除秘密并禁用共享凭证
    #[serde(default)]
    pub clear_secret: bool,
    /// 审核口令的 SM3 摘要；服务端必须再次校验，不能只依赖前端先调验证接口。
    #[cfg_attr(feature = "server", validate(length(min = 64, max = 64)))]
    pub audit_pswd: String,
}

impl std::fmt::Debug for AdmSharedCredentialSaveDto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdmSharedCredentialSaveDto")
            .field("username", &self.username)
            .field("secret", &self.secret.as_ref().map(|_| "***"))
            .field("clear_secret", &self.clear_secret)
            .field("audit_pswd", &"***")
            .finish()
    }
}

/// # 个人凭证保存请求
#[cfg_attr(feature = "server", derive(validator::Validate))]
#[derive(Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmPersonalCredentialSaveDto {
    /// @len 0..=200
    #[cfg_attr(feature = "server", validate(length(max = 200)))]
    pub username: Option<String>,
    /// 密码/token；留空保留原值
    /// @len 0..=4096
    #[cfg_attr(feature = "server", validate(length(max = 4096)))]
    pub secret: Option<String>,
    /// 页面读取到的本人凭证行 ID；未创建时为 "0"。服务端要求必填。
    pub expected_credential_id: Option<U64>,
    /// 页面读取到的本人凭证行版本（不是全局策略版本）。服务端要求必填。
    pub expected_credential_version: Option<U64>,
}

impl std::fmt::Debug for AdmPersonalCredentialSaveDto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdmPersonalCredentialSaveDto")
            .field("username", &self.username)
            .field("secret", &self.secret.as_ref().map(|_| "***"))
            .finish()
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdmCredentialTestDto {
    /// 可选：测试尚未保存的新秘密；为空则测试已存凭证
    pub username: Option<String>,
    pub secret: Option<String>,
}

impl std::fmt::Debug for AdmCredentialTestDto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdmCredentialTestDto")
            .field("username", &self.username)
            .field("secret", &self.secret.as_ref().map(|_| "***"))
            .finish()
    }
}

/// gatex 内部解析请求。调用方身份由独立服务间签名验证，不信任公网用户头。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdmCredentialResolveDto {
    pub app_code: String,
    pub user_id: u64,
    /// gatex 在上游 401 后按策略请求临时共享凭证；普通首次解析为 false。
    #[serde(default)]
    pub prefer_shared: bool,
    pub route_id: Option<u64>,
    pub request_id: Option<String>,
}

/// uiam 发布前批量校验路由绑定；只返回非敏感应用状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdmAppBindingValidateDto {
    pub app_codes: Vec<String>,
}
