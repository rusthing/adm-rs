//! # 应用 VO
//!
//! 菜单树的归属单位，同时也是「应用目录」：后端管理页看全量字段，
//! 消费方（uiam 各端）只读 [`AdmAppDirectoryVo`]。

use robotech::macros::vo;

#[vo]
pub struct AdmAppVo {
    /// 主键
    pub id: u64,
    /// 应用编码
    /// 全局唯一（AK），前端用它区分路由与请求来源
    /// 内置面板靠它匹配本地渲染器，改了就找不到组件
    /// @len 1..=50
    /// @check is_code
    pub code: String,
    /// 名称
    /// 全局唯一（AK）
    /// @len 1..=50
    pub name: String,
    /// 端类型
    /// 1-web（默认）、2-移动端、3-平板端、4-桌面客户端；一个应用只归属一端
    /// @range 1..=4
    pub client_type: i16,
    /// 应用类型
    /// 1-独立应用（默认）：菜单树就是它的路由表，一棵树对应一个前端壳
    /// 2-聚合应用：本身不产出页面组件，菜单是引用其它应用的菜单 + 自定义入口拼出来的
    /// 3-外部应用：平台之外的既有前端，没有菜单树，共用 adm 单点会话，只按 home_url 打开
    /// @range 1..=3
    pub kind: i16,
    /// 入口地址
    /// 站内路径（以 / 开头）或完整 http(s) 地址；内置面板为空
    /// @len 0..=200
    pub home_url: Option<String>,
    /// 图标
    /// 图片地址；为空时前端用名称首字兜底
    /// @len 0..=200
    pub icon: Option<String>,
    /// 联邦远程模块名（如 msg-web）；与 remote_module / remote_entry 同生共死
    /// @len 0..=100
    pub remote_name: Option<String>,
    /// 联邦导出模块名（如 msg-app）
    /// @len 0..=100
    pub remote_module: Option<String>,
    /// 联邦模块入口地址（remoteEntry.js）
    /// @len 0..=200
    pub remote_entry: Option<String>,
    /// 排序值
    /// 全局排序，越小越靠前
    /// @range 0..=9999
    pub sort_order: i32,
    /// 备注
    /// 应用目录里作为一句话简介展示
    /// @len 0..=50
    pub remark: Option<String>,
    /// 是否启用
    /// false 时不可再被选择，不参与鉴权与菜单渲染，历史数据与关联全部保留
    /// 与删除的区别：删除是物理删除（外键 restrict 会挡住），停用只影响后续使用
    pub enabled: bool,
    /// 创建人 ID
    pub creater_id: u64,
    /// 创建时间戳（毫秒）
    pub create_ms: u64,
    /// 最后修改人 ID
    pub updater_id: u64,
    /// 最后修改时间戳（毫秒）
    pub update_ms: u64,
}

/// # 应用目录项
///
/// 消费方（uiam 桌面壳、移动端 App）按端拉取的只读视图，只含渲染一个图标卡
/// 需要的字段。**故意不含** `enabled` / 审计列：这里的每一行都已经过滤过，
/// 前端不需要再判一次，也不该看到内部字段。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmAppDirectoryVo {
    /// 应用主键（字符串雪花 ID），仅供当前用户凭证自助接口使用
    pub app_id: U64,
    /// 应用编码（跨服务稳定标识，渲染器按它匹配）
    pub code: String,
    /// 名称
    pub name: String,
    /// 端类型：1-web、2-移动端、3-平板端、4-桌面客户端
    pub client_type: i16,
    /// 应用类型：1-独立应用、2-聚合应用、3-外部应用
    ///
    /// 消费方据此决定怎么打开：外部应用没有 adm 菜单树，只能按 `home_url`
    /// （站内路径开窗口、完整 http(s) 地址开新标签页），不要按编码去匹配渲染器；
    /// 它的登录态与 adm 共用同一个会话 Cookie，不需要额外换票。
    pub kind: i16,
    /// 入口地址；内置面板为 null
    pub home_url: Option<String>,
    /// 图标地址；为 null 时前端用名称首字兜底
    pub icon: Option<String>,
    /// 联邦远程模块坐标：三者同时有值时按 module federation 动态加载，
    /// 否则按 home_url 决定 iframe / 新标签页。消费方（uiam 桌面壳）据此注册 remote。
    pub remote_name: Option<String>,
    pub remote_module: Option<String>,
    pub remote_entry: Option<String>,
    /// 排序值，越小越靠前
    pub sort_order: i32,
    /// 一句话简介
    pub remark: Option<String>,
    /// 桌面认证策略；未配置时按 none/iframe 处理。不含凭证与测试错误详情。
    pub auth_adapter: Option<String>,
    pub open_mode: Option<String>,
    pub personal_enabled: Option<bool>,
    /// 当前登录用户是否已有启用的个人凭证；无请求用户上下文时为 null。
    pub personal_configured: Option<bool>,
    pub shared_enabled: Option<bool>,
    /// 是否存在启用的共享凭证；不含用户名、测试详情或秘密。
    pub shared_configured: Option<bool>,
    pub allow_shared_fallback: Option<bool>,
}
