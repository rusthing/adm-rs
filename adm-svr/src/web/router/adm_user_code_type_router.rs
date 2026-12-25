// # 用户编码类型路由
//
// `/adm/user-code-type` 下的一整套接口，与
// [`AdmUserCodeTypeCtrl`](crate::web::ctrl::adm_user_code_type_ctrl) 一一对应。
// 整棵路由树挂 Bearer 鉴权中间件。
crate::adm_crud_router!("/adm/user-code-type", adm_user_code_type_ctrl);
