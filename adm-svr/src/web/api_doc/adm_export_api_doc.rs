use robotech::macros::api_doc;

/// # 审计日志导出接口文档
///
/// 契约地址：`/adm/openapi.json`（模块 `export`）
#[api_doc(
    op_log_export,
    login_log_export,
    login_fail_log_export,
    lock_log_export
)]
pub struct AdmExportApiDoc;
