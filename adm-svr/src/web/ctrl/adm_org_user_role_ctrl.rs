use robotech::macros::ctrl;

/// # 组织岗位任职控制器（CRUD）
///
/// 路由前缀 `/adm/org-user-role`，21 个 CRUD 与检索接口全部由宏生成。
/// 这张表是 OA「部门主管」的事实源：某部门的主管 = 本表里该组织 `role_id` 为
/// 部门主管岗位的人（岗位取角色分组「岗位」下的启用角色）。
#[ctrl]
struct AdmOrgUserRoleCtrl;
