// # 组织岗位任职路由
//
// `/adm/org-user-role` 下的一整套接口，与
// [`AdmOrgUserRoleCtrl`](crate::web::ctrl::adm_org_user_role_ctrl) 一一对应。
// 整棵路由树挂 Bearer 鉴权中间件。
crate::adm_crud_router!("/adm/org-user-role", adm_org_user_role_ctrl);
