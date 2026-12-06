//! # 聚合应用菜单引用 DTO
//!
//! 三件事的入参：装配一个引用行（`/adm/menu/ref`）、按来源纠偏（`/ref/resync`）、
//! 巡检（`/ref/check`，只有查询参数，见 `AdmMenuRefCheckQuery`）。
//!
//! 这里**没有** `path` / `component` / `link_type` / `icon` / `keep_alive`：
//! 它们由服务端按来源菜单快照写入，调用方给了也不会生效——快照是服务端的事，
//! 让调用方传等于把「快照与来源一致」这件事交给客户端保证。

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use wheel_rs::serde::{u64_option_serde, u64_serde};

/// # 新增引用菜单
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmMenuRefAddDto {
    /// 聚合应用 ID（`adm_app.kind = 2`）
    #[serde(with = "u64_serde")]
    pub app_id: u64,
    /// 来源菜单 ID：必须属于独立应用（`kind = 1`），且自身不是引用行
    #[serde(with = "u64_serde")]
    pub ref_menu_id: u64,
    /// 挂到聚合应用的哪个目录下：不传（或 null）表示挂在根上
    /// 取的是目录节点的 `treeCode`，不是 `code`
    pub parent_code: Option<String>,
    /// 引用行自己的编码：不传时用 `ref_` + 来源编码
    /// 同一应用内唯一，前端用它做路由 name，改名/重排不影响它
    pub code: Option<String>,
    /// 引用行自己的名称：不传时沿用来源名称
    /// 门户里通常要改名（比如把「任务列表」叫成「调度」），所以允许覆盖
    pub name: Option<String>,
}

/// # 批量装配入参
///
/// 一次把来源应用的若干子树摘进门户。`subtree` 保留层级（源目录也生成目录引用行），
/// `flat` 只取叶子、全部挂在 `parentCode` 下。已存在的引用行（同一 `ref_menu_id`）
/// 跳过，「导入两次」与「导入一次」结果相同。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmMenuRefImportDto {
    /// 聚合应用 ID（`adm_app.kind = 2`）
    #[serde(with = "u64_serde")]
    pub app_id: u64,
    /// 来源应用编码（`kind = 1`）
    pub src_app_code: String,
    /// 要引入的源子树根（`treeCode` 列表）；为空表示整棵源树
    #[serde(default)]
    pub src_tree_codes: Vec<String>,
    /// 挂到门户的哪个目录下：不传表示挂在根上
    pub parent_code: Option<String>,
    /// `subtree`（默认，保留层级）/ `flat`（只取叶子）
    #[serde(default)]
    pub mode: Option<String>,
}

/// # 引用纠偏入参
///
/// `app_id` 与 `id` 二选一（都传时以 `id` 为准）：按应用纠偏用于 perm-sync 之后
/// 的统一收敛，按行纠偏用于管理页上单个入口的「立即同步」。
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmMenuRefResyncDto {
    /// 只纠偏某个聚合应用下的全部引用行
    #[serde(default, with = "u64_option_serde")]
    pub app_id: Option<u64>,
    /// 只纠偏某一行引用行
    #[serde(default, with = "u64_option_serde")]
    pub id: Option<u64>,
}

/// # 巡检查询参数
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdmMenuRefCheckQuery {
    /// 只看某个应用；缺省看全部
    pub app_id: Option<u64>,
}
