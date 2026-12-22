//! # 角色用户 DTO
//!
//! 角色与用户的多对多授权关系；org_id 为空表示全局角色绑定（不限组织），
//! 非空表示该角色绑定仅在该组织及其子树内生效

use robotech::macros::crud_dto;

#[crud_dto]
pub struct AdmRoleUserDto {
    /// 用户 ID
    /// 关联 user；(user_id, role_id, org_id) 组合唯一：全局绑定最多一个（org_id IS NULL），同一组织绑定最多一个（org_id IS NOT NULL）
    pub user_id: u64,
    /// 角色 ID
    /// 关联 role；(user_id, role_id, org_id) 组合唯一：全局绑定最多一个（org_id IS NULL），同一组织绑定最多一个（org_id IS NOT NULL）
    pub role_id: u64,
    /// 组织 ID
    /// 关联 org；为空表示全局角色绑定（不限组织），非空表示该角色绑定仅在该组织及其子树内生效
    pub org_id: Option<u64>,
}
