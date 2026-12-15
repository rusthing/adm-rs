use robotech::macros::api_doc;

/// 应用访问认证与个人凭证接口文档。
#[api_doc(
    admin_status,
    save_config,
    save_shared,
    save_shared_v2,
    my_status,
    save_my,
    save_my_v2,
    delete_my,
    delete_my_v2
)]
pub struct AdmAppAccessApiDoc;
