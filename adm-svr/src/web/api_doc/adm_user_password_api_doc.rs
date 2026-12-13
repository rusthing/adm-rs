use robotech::macros::api_doc;

/// # 用户口令管理接口文档
///
/// Swagger 地址：`/adm/user-password/openapi.json`
#[api_doc(reset_password, init_password, get_init_password_rule, save_init_password_rule)]
pub struct AdmUserPasswordApiDoc;
