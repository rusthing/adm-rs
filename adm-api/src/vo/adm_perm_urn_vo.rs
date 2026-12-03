//! # 权限 URN VO
//!
//! `adm_perm_urn` 是权限的子表：一条权限可以挂多条 `METHOD:路径`。

use robotech::macros::vo;

#[vo]
pub struct AdmPermUrnVo {
    /// 主键
    pub id: u64,
    /// 权限 ID
    pub perm_id: u64,
    /// URN
    /// 格式 METHOD:路径；不唯一
    /// @len 1..=100
    pub urn: String,
    /// 是否启用
    pub enabled: bool,
    /// 是否人工停用
    pub manual_disabled: bool,
    /// 备注
    /// @len 0..=50
    pub remark: Option<String>,
    /// 创建人 ID
    pub creater_id: u64,
    /// 创建时间戳（毫秒）
    pub create_ms: u64,
    /// 最后修改人 ID
    pub updater_id: u64,
    /// 最后修改时间戳（毫秒）
    pub update_ms: u64,
}
