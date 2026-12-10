//! # 角色应用范围 VO
//!
//! 角色与应用的多对多关联，决定该角色能看到哪些应用。
//! 只管可见范围，不管功能权限；功能权限由 role_menu / role_perm 决定。

use robotech::macros::vo;

#[vo]
pub struct AdmRoleAppScopeVo {
    /// 主键
    pub id: u64,
    /// 角色 ID
    /// 关联 role；(role_id, app_id) 唯一（AK）
    pub role_id: u64,
    /// 应用 ID
    /// 关联 app；(role_id, app_id) 唯一（AK）
    pub app_id: u64,
    /// 创建人 ID
    pub creater_id: u64,
    /// 创建时间戳（毫秒）
    pub create_ms: u64,
    /// 最后修改人 ID
    pub updater_id: u64,
    /// 最后修改时间戳（毫秒）
    pub update_ms: u64,
}
