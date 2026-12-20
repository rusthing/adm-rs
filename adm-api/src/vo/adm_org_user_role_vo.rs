//! # 组织岗位任职 VO
//!
//! 组织 × 人 × 岗位 的三元组。同一人可在多个组织任职，同一组织可有多名主管，
//! 但 (org_id, user_id, role_id) 不允许重复。

use robotech::macros::vo;

#[vo]
pub struct AdmOrgUserRoleVo {
    /// 主键
    pub id: u64,
    /// 组织 ID
    /// 关联 org；(org_id, user_id, role_id) 唯一（AK）
    pub org_id: u64,
    /// 用户 ID
    /// 关联 user；(org_id, user_id, role_id) 唯一（AK）
    pub user_id: u64,
    /// 岗位（角色）ID
    /// 关联 role；(org_id, user_id, role_id) 唯一（AK）
    pub role_id: u64,
    /// 创建人 ID
    pub creater_id: u64,
    /// 创建时间戳（毫秒）
    pub create_ms: u64,
    /// 最后修改人 ID
    pub updater_id: u64,
    /// 最后修改时间戳（毫秒）
    pub update_ms: u64,
}
