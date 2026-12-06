//! # 聚合应用菜单引用 VO
//!
//! 纠偏与巡检的返回。两者都是**问题清单**而不是全量清单：
//! 装配成功的引用行不需要每天被人看一遍，需要被看见的只有「来源没了」和「快照过期了」。

use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;
use utoipa::ToSchema;
use wheel_rs::serde::u64_serde;

/// # 一行引用行的巡检结果
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmMenuRefCheckItemVo {
    /// 引用行 ID
    #[serde(with = "u64_serde")]
    pub id: u64,
    /// 聚合应用 ID
    #[serde(with = "u64_serde")]
    pub app_id: u64,
    /// 聚合应用编码
    pub app_code: String,
    /// 引用行编码
    pub code: String,
    /// 引用行名称
    pub name: String,
    /// 引用行当前路径（快照值）
    pub path: String,
    /// 来源菜单 ID
    #[serde(with = "u64_serde")]
    pub ref_menu_id: u64,
    /// 来源菜单编码；来源已被删掉时为空
    pub ref_menu_code: Option<String>,
    /// 来源状态：
    /// `missing` 来源已删除、`disabled` 来源停用、`hidden` 来源隐藏、
    /// `chained` 来源本身是引用行（深度 > 1）、`absent-app` 来源应用停用或已删除、
    /// `ok` 来源可用（此时 `drift` 才可能有值）
    pub source_state: String,
    /// 与来源不一致的快照字段（`path` / `component` / `linkType` / `icon` / `keepAlive`）
    pub drift: Vec<String>,
}

/// # 一次批量装配的结果
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmMenuRefImportVo {
    /// 新建的引用行数
    #[serde(with = "u64_serde")]
    pub imported: u64,
    /// 跳过的行数（已存在 / 来源停用或隐藏 / 路径已占用 / 父级被跳过）
    #[serde(with = "u64_serde")]
    pub skipped: u64,
    /// 跳过明细，`源菜单名：原因`
    pub skipped_items: Vec<String>,
    /// 装配出来但没绑任何 perm 的入口（裸入口清单）：只是显示门，接口拦截仍在来源服务
    pub unbind: Vec<String>,
}

/// # 一次纠偏的结果
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmMenuRefResyncVo {
    /// 扫描过的引用行数
    #[serde(with = "u64_serde")]
    pub checked: u64,
    /// 快照被纠正的行数
    #[serde(with = "u64_serde")]
    pub updated: u64,
    /// 因来源不可用而被停用的行数（不删除：引用行是门户自己的配置）
    #[serde(with = "u64_serde")]
    pub disabled: u64,
}
