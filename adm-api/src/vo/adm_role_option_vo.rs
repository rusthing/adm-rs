//! # 桌面布局角色选项 VO

use robotech::api::U64;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// 桌面布局编辑器使用的最小角色选项。
///
/// 不包含备注、数据范围、审计字段或权限信息；ID 与其它 u64 字段一样
/// 序列化为字符串，避免前端 JS 精度丢失。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmRoleOptionVo {
    pub id: U64,
    pub name: String,
    pub sort_order: i32,
}
