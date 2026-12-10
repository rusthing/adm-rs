use robotech::macros::svc;

/// # 角色应用范围服务
///
/// 只维护角色与应用的白名单绑定；可见范围的消费方是 `AdmDataScope`
/// （目录接口与 DAO 强制过滤）和 `AdmDashboardSvc::load_menus`。
#[svc]
pub struct AdmRoleAppScopeSvc;
