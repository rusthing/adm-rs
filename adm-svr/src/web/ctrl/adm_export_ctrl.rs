//! # 审计日志导出控制器
//!
//! 四个只读日志页各自的导出端点：接收列表检索条件与可见列，由 adm 查数、
//! IEH 渲染文件，最后以附件流直接返回浏览器（不暴露 IEH 能力面给普通账号）。

use crate::dto::{AdmLogExportDto, AdmUiExportRenderDto};
use crate::svc::{AdmExportSvc, LogExportKind};
use crate::web::auth::{current_session_id, current_user_id};
use crate::web::op_log_audit::record_manual_audit;
use axum::body::Body;
use axum::debug_handler;
use axum::extract::Json;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::{IntoResponse, Response};
use robotech::web::CtrlError;

async fn export_log_response(
    kind: LogExportKind,
    headers: HeaderMap,
    dto: Result<Json<AdmLogExportDto>, JsonRejection>,
) -> Result<Response, CtrlError> {
    let Json(dto) = match dto {
        Ok(payload) => payload,
        Err(rejection) => return Ok(rejection.into_response()),
    };
    let user_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    let session_id = current_session_id(&headers);
    let exported = AdmExportSvc::export_log(kind, dto, user_id).await?;
    record_manual_audit(
        user_id,
        session_id,
        "export",
        kind.title(),
        kind.urn(),
        Some(format!("{}（{} 行）", exported.file_name, exported.rows)),
    )
    .await;

    let mut response = Response::new(Body::from(exported.bytes)).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&exported.content_type)
            .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&content_disposition(&exported.file_name))
            .unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );
    Ok(response)
}

fn content_disposition(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let mut encoded = String::new();
    for byte in name.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'.' | b'_' | b'-') {
            encoded.push(*byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

#[utoipa::path(
    post,
    path = "/adm/op-log/export",
    request_body = AdmLogExportDto,
    responses((status = OK, description = "导出文件流", body = Vec<u8>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn op_log_export(
    headers: HeaderMap,
    dto: Result<Json<AdmLogExportDto>, JsonRejection>,
) -> Result<Response, CtrlError> {
    export_log_response(LogExportKind::OpLog, headers, dto).await
}

#[utoipa::path(
    post,
    path = "/adm/login-log/export",
    request_body = AdmLogExportDto,
    responses((status = OK, description = "导出文件流", body = Vec<u8>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn login_log_export(
    headers: HeaderMap,
    dto: Result<Json<AdmLogExportDto>, JsonRejection>,
) -> Result<Response, CtrlError> {
    export_log_response(LogExportKind::LoginLog, headers, dto).await
}

#[utoipa::path(
    post,
    path = "/adm/login-fail-log/export",
    request_body = AdmLogExportDto,
    responses((status = OK, description = "导出文件流", body = Vec<u8>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn login_fail_log_export(
    headers: HeaderMap,
    dto: Result<Json<AdmLogExportDto>, JsonRejection>,
) -> Result<Response, CtrlError> {
    export_log_response(LogExportKind::LoginFailLog, headers, dto).await
}

#[utoipa::path(
    post,
    path = "/adm/lock-log/export",
    request_body = AdmLogExportDto,
    responses((status = OK, description = "导出文件流", body = Vec<u8>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn lock_log_export(
    headers: HeaderMap,
    dto: Result<Json<AdmLogExportDto>, JsonRejection>,
) -> Result<Response, CtrlError> {
    export_log_response(LogExportKind::LockLog, headers, dto).await
}


#[utoipa::path(
    post,
    path = "/adm/export/render",
    request_body = AdmUiExportRenderDto,
    responses((status = OK, description = "导出文件流", body = Vec<u8>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn ui_export_render(
    headers: HeaderMap,
    dto: Result<Json<AdmUiExportRenderDto>, JsonRejection>,
) -> Result<Response, CtrlError> {
    let Json(dto) = match dto {
        Ok(payload) => payload,
        Err(rejection) => return Ok(rejection.into_response()),
    };
    let user_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    let exported = AdmExportSvc::render_ui_export(dto, user_id).await?;
    let mut response = Response::new(Body::from(exported.bytes)).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&exported.content_type)
            .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&content_disposition(&exported.file_name))
            .unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );
    Ok(response)
}
