use robotech::macros::api_doc;

/// # 通用列表导入代理接口文档
///
/// 契约地址：`/adm/openapi.json`（模块 `import`）
#[api_doc(
    import_template,
    import_upload,
    import_preview,
    import_run,
    import_run_status,
    import_run_errors,
    import_callback
)]
pub struct AdmImportApiDoc;
