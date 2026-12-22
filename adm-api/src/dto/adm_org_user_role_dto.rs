//! # 组织岗位任职 DTO
//!
//! 组织 × 人 × 岗位 的三元组：某人在某部门担任什么岗位。
//! 与 `adm_role_user`（全局角色成员）、`adm_role_org_scope`（角色生效范围）不同，
//! 这张表回答的是「**这个部门**的主管是谁」，是 OA 审批人的事实源。
//! 岗位取角色分组「岗位」（含子分组）下的启用角色，服务层写入时校验。

use robotech::macros::crud_dto;

#[crud_dto]
pub struct AdmOrgUserRoleDto {
    /// 组织 ID
    /// 关联 org；(org_id, user_id, role_id) 唯一（AK）
    pub org_id: u64,
    /// 用户 ID
    /// 关联 user；(org_id, user_id, role_id) 唯一（AK）
    pub user_id: u64,
    /// 岗位（角色）ID
    /// 关联 role；(org_id, user_id, role_id) 唯一（AK）
    pub role_id: u64,
}
