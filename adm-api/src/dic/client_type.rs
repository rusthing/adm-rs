use robotech::macros::dic;
use strum::{AsRefStr, Display, EnumString};

/// # 端类型
///
/// 对应 `adm_app.client_type`。一个应用只归属一端：web 端（浏览器 + uiam 桌面壳）、
/// 移动端 App、平板端 App、桌面客户端各拉各的目录，互不混排。
///
/// 做成列而不是「按 code 前缀约定」：新增一端（比如小程序）只加一个枚举值，
/// 消费方按值过滤，不需要在十来个前端里各写一遍白名单。
///
/// 被 `AdmAppVo` 用作字段，所以必须声明 `default`。
#[dic(default = Web)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, AsRefStr, Display, EnumString)]
#[strum(serialize_all = "kebab-case")]
pub enum ClientType {
    /// Web（浏览器页面与 uiam 桌面壳，默认值）
    Web = 1,
    /// 移动端 App
    Mobile = 2,
    /// 平板端 App
    Tablet = 3,
    /// 桌面客户端（Electron / Tauri 一类）
    Desktop = 4,
}
