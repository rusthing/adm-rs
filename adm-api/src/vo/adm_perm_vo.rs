//! # 权限 VO
//!
//! 一个权限 = 主体 + 操作；HTTP 路径（URN）挂在 `adm_perm_urn` 子表，
//! 一条权限可以对应多条 URN；与角色的关联见 role_perm，与菜单的关联见 menu_perm

use robotech::api::U64;
use serde::{Deserialize, Serialize};
use serde_with::{serde_as, skip_serializing_none};
use utoipa::ToSchema;

#[cfg(feature = "server")]
use derive_setters::Setters;
#[cfg(feature = "server")]
use o2o::o2o;
#[cfg(feature = "server")]
use sea_orm::DerivePartialModel;
#[cfg(feature = "server")]
use typed_builder::TypedBuilder;

#[cfg(feature = "server")]
use crate::mo::adm_perm::{Entity, Model, ModelEx};

/// 权限下的一条 URN 明细（含逐条启用状态）。
#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmPermUrnItemVo {
    /// URN 主键
    pub id: U64,
    /// URN，格式 `METHOD:路径`
    pub urn: String,
    /// 是否启用；停用后不参与鉴权
    pub enabled: bool,
    /// 备注
    pub remark: Option<String>,
}

#[cfg(feature = "server")]
#[skip_serializing_none]
#[derive(
    o2o,
    ToSchema,
    DerivePartialModel,
    Debug,
    Serialize,
    Deserialize,
    Clone,
    Setters,
    TypedBuilder,
)]
#[from_owned(Model)]
#[serde(rename_all = "camelCase")]
#[serde_as]
#[builder]
#[sea_orm(entity = "Entity")]
pub struct AdmPermVo {
    /// 主键
    #[from(~.into())]
    pub id: U64,
    /// 权限分组 ID
    /// 关联 perm_group；(group_id, name) 唯一，不同分组可以重名
    #[from(~.into())]
    pub group_id: U64,
    /// 主体
    /// 权限作用的业务对象，直接存中文名（人员 / 组织 / 用户 / 角色 / 菜单 ...），
    /// 与 perm_group 第三层主体分组同名；权限名称只写动作
    pub subject: String,
    /// 操作类型编码
    /// 必填；关联 op_type.code（存编码不是 ID）
    pub op_type_code: String,
    /// 名称
    /// 同一分组内唯一（AK）
    pub name: String,
    /// URN 列表
    /// 一条权限可以挂多条 `METHOD:路径`；读取接口会按 perm_id 回填
    #[ghost(Vec::new())]
    #[sea_orm(skip)]
    pub urns: Vec<String>,
    /// URN 明细（含逐条启用状态），供权限编辑页渲染开关
    #[ghost(Vec::new())]
    #[sea_orm(skip)]
    pub urn_items: Vec<AdmPermUrnItemVo>,
    /// 排序值
    /// 同一分组内排序，越小越靠前
    pub sort_order: i32,
    /// 备注
    #[builder(default, setter(into))]
    pub remark: Option<String>,
    /// 是否启用
    /// false 时不可再被选择，不参与鉴权与菜单渲染，历史数据与关联全部保留
    pub enabled: bool,
    /// 创建人 ID
    #[from(~.into())]
    pub creater_id: U64,
    /// 创建时间戳（毫秒）
    #[from(~.into())]
    pub create_ms: U64,
    /// 最后修改人 ID
    #[from(~.into())]
    pub updater_id: U64,
    /// 最后修改时间戳（毫秒）
    #[from(~.into())]
    pub update_ms: U64,
}

#[cfg(feature = "server")]
#[skip_serializing_none]
#[derive(o2o, ToSchema, Debug, Serialize, Deserialize, Clone, Setters, TypedBuilder)]
#[from_owned(ModelEx)]
#[serde(rename_all = "camelCase")]
#[serde_as]
#[builder]
pub struct AdmPermExVo {
    /// 主键
    #[from(~.into())]
    pub id: U64,
    /// 权限分组 ID
    #[from(~.into())]
    pub group_id: U64,
    /// 主体
    pub subject: String,
    /// 操作类型编码
    pub op_type_code: String,
    /// 名称
    pub name: String,
    /// URN 列表
    #[ghost(Vec::new())]
    pub urns: Vec<String>,
    /// 排序值
    pub sort_order: i32,
    /// 备注
    #[builder(default, setter(into))]
    pub remark: Option<String>,
    /// 是否启用
    pub enabled: bool,
    /// 创建人 ID
    #[from(~.into())]
    pub creater_id: U64,
    /// 创建时间戳（毫秒）
    #[from(~.into())]
    pub create_ms: U64,
    /// 最后修改人 ID
    #[from(~.into())]
    pub updater_id: U64,
    /// 最后修改时间戳（毫秒）
    #[from(~.into())]
    pub update_ms: U64,
}

#[cfg(not(feature = "server"))]
#[skip_serializing_none]
#[derive(ToSchema, Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
#[serde_as]
pub struct AdmPermVo {
    /// 主键
    pub id: U64,
    /// 权限分组 ID
    pub group_id: U64,
    /// 主体
    pub subject: String,
    /// 操作类型编码
    pub op_type_code: String,
    /// 名称
    pub name: String,
    /// URN 列表
    pub urns: Vec<String>,
    /// URN 明细（含逐条启用状态）
    pub urn_items: Vec<AdmPermUrnItemVo>,
    /// 排序值
    pub sort_order: i32,
    /// 备注
    pub remark: Option<String>,
    /// 是否启用
    pub enabled: bool,
    /// 创建人 ID
    pub creater_id: U64,
    /// 创建时间戳（毫秒）
    pub create_ms: U64,
    /// 最后修改人 ID
    pub updater_id: U64,
    /// 最后修改时间戳（毫秒）
    pub update_ms: U64,
}

#[cfg(not(feature = "server"))]
#[skip_serializing_none]
#[derive(ToSchema, Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
#[serde_as]
pub struct AdmPermExVo {
    /// 主键
    pub id: U64,
    /// 权限分组 ID
    pub group_id: U64,
    /// 主体
    pub subject: String,
    /// 操作类型编码
    pub op_type_code: String,
    /// 名称
    pub name: String,
    /// URN 列表
    pub urns: Vec<String>,
    /// 排序值
    pub sort_order: i32,
    /// 备注
    pub remark: Option<String>,
    /// 是否启用
    pub enabled: bool,
    /// 创建人 ID
    pub creater_id: U64,
    /// 创建时间戳（毫秒）
    pub create_ms: U64,
    /// 最后修改人 ID
    pub updater_id: U64,
    /// 最后修改时间戳（毫秒）
    pub update_ms: U64,
}
