//! # 权限 DTO
//!
//! 一个权限 = 主体 + 操作；HTTP 路径（URN）挂在 `adm_perm_urn` 子表，一条权限
//! 可以对应多条 URN，URN 全局唯一（1:1 权限）。
//!
//! 校验标签：`@len` / `@range` 是结构约束，`@check is_xxx` 调
//! `wheel_rs::regex_utils` 的谓词做语义校验（能带校验位），`@unit` 只是单位说明。

use robotech::macros::crud_dto;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// 单条 URN 的编辑输入：URN + 该条的启用状态。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmPermUrnInput {
    /// URN，格式 `METHOD:路径`
    pub urn: String,
    /// 是否启用；停用后不参与鉴权，且只能人工再启用（服务上报不会覆盖）
    #[serde(default = "urn_enabled_default")]
    pub enabled: bool,
}

fn urn_enabled_default() -> bool {
    true
}

#[crud_dto]
pub struct AdmPermDto {
    /// 权限分组 ID
    /// 关联 perm_group；(group_id, name) 唯一，不同分组可以重名
    pub group_id: u64,
    /// 主体
    /// 权限作用的业务对象，直接存中文名（人员 / 组织 / 用户 / 角色 / 菜单 ...），
    /// 与 perm_group 第三层主体分组同名；权限名称只写动作，不再带「用户-」这类前缀
    /// @len 1..=50
    pub subject: String,
    /// 操作类型编码
    /// 必填；关联 op_type.code（存编码不是 ID），一个权限点必须能对应一种操作类型，
    /// 不允许为空，取值受 op_type 字典限制
    /// @len 1..=50
    /// @check is_code
    pub op_type_code: String,
    /// 名称
    /// 同一分组内唯一（AK）
    /// @len 1..=50
    pub name: String,
    /// URN 列表（含逐条启用状态）
    /// 一条权限可以挂多条 `METHOD:路径`，URN 全局唯一；新增/修改时按 URN 合并：
    /// 已存在的更新 enabled，新增的按传入 enabled 落库，不再提交的删除。必须至少一条。
    /// 人工停用的 URN 只能人工再启用，服务路由上报不会把它恢复。
    #[req_only]
    pub urns: Vec<AdmPermUrnInput>,
    /// 排序值
    /// 同一分组内排序，越小越靠前；由服务端自动分配，前端不可提交
    /// @range 0..=9999
    #[fill_by_svc]
    pub sort_order: i32,
    /// 备注
    /// @len 0..=50
    pub remark: Option<String>,
    /// 是否启用
    /// false 时不可再被选择，不参与鉴权与菜单渲染，历史数据与关联全部保留
    /// 与删除的区别：删除是物理删除（外键 restrict 会挡住），停用只影响后续使用
    #[db_default]
    pub enabled: bool,
}
