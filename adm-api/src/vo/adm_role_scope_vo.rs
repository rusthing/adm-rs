//! # 角色可见范围 VO
//!
//! 三条独立轴各一张表：`adm_role_realm_scope` / `adm_role_org_scope` /
//! `adm_role_app_scope`，这里合并成一个带 `scopeType` 的列表下发给 `/me`。
//! 可见范围是白名单，只决定「能看/能进哪些」，不决定功能权限；
//! 角色没有配置任何行时该维度全量可见。

use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;
use utoipa::ToSchema;
use wheel_rs::serde::u64_serde;

/// # 角色可见范围
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmRoleScopeVo {
    #[serde(with = "u64_serde")]
    pub id: u64,
    #[serde(with = "u64_serde")]
    pub role_id: u64,
    pub role_name: Option<String>,
    /// 领域 ID（`scopeType=realm`）
    pub realm_id: Option<String>,
    /// 组织 ID（`scopeType=org`）
    pub org_id: Option<String>,
    /// 应用 ID（`scopeType=app`）
    pub app_id: Option<String>,
    /// `realm` / `org` / `app`
    pub scope_type: String,
}
