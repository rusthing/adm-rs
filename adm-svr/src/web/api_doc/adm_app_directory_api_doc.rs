use robotech::macros::api_doc;

/// # 应用目录接口文档
///
/// 手写接口，只列自己有的那一个（CRUD 那 21 个在
/// [`AdmAppApiDoc`](crate::web::api_doc::AdmAppApiDoc) 里）。
/// Swagger 地址：`/adm-app-directory/openapi.json`
#[api_doc(directory)]
pub struct AdmAppDirectoryApiDoc;
