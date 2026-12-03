//! # 权限 URN DTO
//!
//! `adm_perm_urn` 是权限的子表：一条权限可以挂多条 `METHOD:路径`，URN 全局唯一
//! （1:1 权限）。

use robotech::macros::crud_dto;

#[crud_dto]
pub struct AdmPermUrnDto {
    /// 权限 ID
    /// 关联 adm_perm.id；删除权限前必须先清理本表
    pub perm_id: u64,
    /// URN
    /// 格式 METHOD:路径，如 GET:/api/v1/users；**全局唯一**
    /// @len 1..=100
    pub urn: String,
    /// 是否启用
    /// false 时不参与鉴权，历史数据保留
    #[db_default]
    pub enabled: bool,
    /// 是否人工停用
    /// true 时服务路由上报不得自动恢复 enabled，只能人工再启用
    #[db_default]
    pub manual_disabled: bool,
    /// 备注
    /// @len 0..=50
    pub remark: Option<String>,
}
