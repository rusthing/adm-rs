//! # 导航菜单 VO
//!
//! `/adm/auth/me` 下发的菜单行。它是 [`AdmMenuVo`](crate::vo::AdmMenuVo) 的**只读投影**：
//! 表字段一列不少，另外带上引用行解析出来的来源应用信息。
//!
//! 为什么不直接给 `AdmMenuVo` 加字段：那个结构由 `#[vo]` 宏生成，字段必须与
//! `mo::adm_menu::Model` 一一对应（o2o 的 `from_owned` + sea-orm 的 `DerivePartialModel`
//! 都按表列推导），来源应用的 `code` / `home_url` 是 join 出来的、不在 `adm_menu` 上。
//!
//! 为什么不另发一张「menuId → 来源应用」的侧表让前端自己关联：侧表要求前端每个消费者
//! （侧栏、面包屑、⌘K、首页快捷入口）都多接一个 Map 并多传一个参数，而它们真正需要的
//! 只是「这一行点下去要不要出壳、出到哪个壳」——把答案放在行内，判断就还是行内的一行 if。
//!
//! 引用行（`refMenuId` 非空）的 `refAppCode` / `refAppHomeUrl` 一定同时非空：
//! 来源应用被停用、来源菜单被停用 / 隐藏 / 删除的行在服务端就被整行过滤掉了，
//! 不下发一个必然 404 的入口。

use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;
use utoipa::ToSchema;
use wheel_rs::serde::{u64_option_serde, u64_serde};

/// # 导航菜单（`/adm/auth/me` 的菜单行）
#[skip_serializing_none]
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmNavMenuVo {
    /// 主键
    #[serde(with = "u64_serde")]
    pub id: u64,
    /// 所属应用 ID：引用行这里是**聚合应用**（门户）自己的 ID
    #[serde(with = "u64_serde")]
    pub app_id: u64,
    /// 树编码
    pub tree_code: String,
    /// 编码
    pub code: String,
    /// 名称
    pub name: String,
    /// 路径
    pub path: String,
    /// 组件路径
    pub component: Option<String>,
    /// 链接类型：1 内链 / 2 外链 / 3 内嵌 iframe
    pub link_type: i16,
    /// 引用来源菜单 ID：非空表示这是引用行
    #[serde(with = "u64_option_serde")]
    pub ref_menu_id: Option<u64>,
    /// 图标
    pub icon: Option<String>,
    /// 是否缓存
    pub keep_alive: bool,
    /// 是否显示
    pub visible: bool,
    /// 备注
    pub remark: Option<String>,
    /// 是否启用
    pub enabled: bool,
    /// 创建人 ID
    #[serde(with = "u64_serde")]
    pub creater_id: u64,
    /// 创建时间戳（毫秒）
    #[serde(with = "u64_serde")]
    pub create_ms: u64,
    /// 最后修改人 ID
    #[serde(with = "u64_serde")]
    pub updater_id: u64,
    /// 最后修改时间戳（毫秒）
    #[serde(with = "u64_serde")]
    pub update_ms: u64,
    /// 来源菜单真正所属的应用 ID（非引用行为空）
    #[serde(with = "u64_option_serde")]
    pub ref_app_id: Option<u64>,
    /// 来源应用编码（非引用行为空），如 `jobx`
    pub ref_app_code: Option<String>,
    /// 来源应用入口地址（非引用行为空），跨壳跳转时与 `path` 拼成完整地址
    pub ref_app_home_url: Option<String>,
    /// 来源菜单编码（非引用行为空），纠偏与巡检报错时用它定位
    pub ref_menu_code: Option<String>,
}
