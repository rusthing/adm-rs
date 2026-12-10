// # 角色应用范围路由
//
// `/adm/role-app-scope` 下的一整套接口，与
// [`AdmRoleAppScopeCtrl`](crate::web::ctrl::adm_role_app_scope_ctrl) 一一对应。
// 整棵路由树挂 Bearer 鉴权中间件。
crate::adm_crud_router!("/adm/role-app-scope", adm_role_app_scope_ctrl);
