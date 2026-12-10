//! # 应用 DTO
//!
//! 菜单树的归属单位，同时也是**应用目录**本身：叫什么、属于哪一端、点开去哪个地址。
//! `code` 是跨服务契约的一部分（uiam 按 code 匹配本地渲染器），其余字段都是展示层。
//!
//! 校验标签：`@len` / `@range` 是结构约束，`@check is_xxx` 调
//! `wheel_rs::regex_utils` 的谓词做语义校验（能带校验位），`@unit` 只是单位说明。

use robotech::macros::crud_dto;

#[crud_dto]
pub struct AdmAppDto {
    /// 应用编码
    /// 全局唯一（AK），前端用它区分路由与请求来源
    /// 内置面板（settings / api / about / life 等）靠它匹配本地渲染器，改了就找不到组件
    /// @len 1..=50
    /// @check is_code
    pub code: String,
    /// 名称
    /// 全局唯一（AK）
    /// @len 1..=50
    pub name: String,
    /// 端类型
    /// 1-web（默认，浏览器与 uiam 桌面壳）、2-移动端、3-平板端、4-桌面客户端
    /// 一个应用只归属一端，消费方按端拉目录
    /// @range 1..=4
    #[db_default]
    pub client_type: i16,
    /// 应用类型
    /// 1-独立应用（默认）：菜单树就是它的路由表，一棵树对应一个前端壳
    /// 2-聚合应用：本身不产出页面组件，菜单由引用其它应用的菜单 + 自定义入口拼装，
    /// 点入口跳到归属应用里打开；被引用期间不能改回 1（服务端校验）
    /// 3-外部应用：本平台之外的既有前端（如老 admin-web），没有 adm 菜单树；
    /// 登录共用 adm 单点会话（同源 adm_auth_token Cookie），不再单独登录；
    /// 桌面上只按 home_url 打开，站内路径开窗口，完整 http(s) 地址开新标签页
    /// @range 1..=3
    #[db_default]
    pub kind: i16,
    /// 入口地址
    /// 站内路径（以 / 开头，如 /syn-web/）或完整 http(s) 地址
    /// 内置面板（由前端按 code 渲染的窗口）留空
    /// @len 0..=200
    pub home_url: Option<String>,
    /// 图标
    /// 图片地址（http(s) 或 / 开头的站内路径）；为空时前端用名称首字兜底
    /// @len 0..=200
    pub icon: Option<String>,
    /// 联邦远程模块名
    /// 与子应用 vite.config 的 federation.name 一致（如 msg-web / adm-web）
    /// 三列（remote_name / remote_module / remote_entry）要么全填、要么全空：
    /// 全填时 uiam 桌面按 module federation 动态加载，留空时按 home_url 开 iframe / 新标签页
    /// @len 0..=100
    pub remote_name: Option<String>,
    /// 联邦导出模块名
    /// 子应用 exposes 里的键，如 msg-app（完整 id 为 remote_name/remote_module）
    /// @len 0..=100
    pub remote_module: Option<String>,
    /// 联邦模块入口地址
    /// remoteEntry.js 的站内路径（以 / 开头）或完整 http(s) 地址；带 -rs 前缀的按实际填
    /// @len 0..=200
    pub remote_entry: Option<String>,
    /// 排序值
    /// 全局排序，越小越靠前；由服务端自动分配，前端不可提交
    /// @range 0..=9999
    #[fill_by_svc]
    pub sort_order: i32,
    /// 备注
    /// 应用目录里作为一句话简介展示
    /// @len 0..=50
    pub remark: Option<String>,
    /// 是否启用
    /// false 时不可再被选择，不参与鉴权与菜单渲染，历史数据与关联全部保留
    /// 与删除的区别：删除是物理删除（外键 restrict 会挡住），停用只影响后续使用
    #[db_default]
    pub enabled: bool,
}
