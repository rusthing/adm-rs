//! # 角色应用范围 DTO
//!
//! 角色与应用的多对多关联，决定该角色能看到哪些应用。
//! 只管可见范围，不管功能权限；功能权限由 role_menu / role_perm 决定。

use robotech::macros::crud_dto;

#[crud_dto]
pub struct AdmRoleAppScopeDto {
    /// 角色 ID
    /// 关联 role；(role_id, app_id) 唯一（AK）
    pub role_id: u64,
    /// 应用 ID
    /// 关联 app；(role_id, app_id) 唯一（AK）
    pub app_id: u64,
}
