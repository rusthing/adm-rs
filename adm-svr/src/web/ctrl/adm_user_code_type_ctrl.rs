use robotech::macros::ctrl;

/// # 用户编码类型控制器（CRUD）
///
/// 路由前缀 `/adm/user-code-type`，21 个 CRUD 与检索接口全部由宏生成。
#[ctrl]
struct AdmUserCodeTypeCtrl;
