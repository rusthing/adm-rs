use robotech::macros::api_doc;

/// # 用户口令管理接口文档
///
/// 契约地址：`/adm/openapi.json`（模块 `user-password`）
#[api_doc(reset_password, init_password, get_init_password_rule, save_init_password_rule)]
pub struct AdmUserPasswordApiDoc;
