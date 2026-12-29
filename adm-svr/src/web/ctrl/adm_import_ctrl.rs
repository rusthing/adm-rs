//! # 通用列表导入代理控制器
//!
//! 列表工具栏「导入」的一组端点：模板 / 上传 / 预览 / 发起 / 查状态 / 下载错误都要求登录
//! （挂 `require_auth`，从 `X-User-Id` 取操作者）；`/adm/import/callback/{token}` 是 IEH
//! 批量回调入口，不挂登录态，凭 URL 里的随机 token 鉴权，应答是**裸 JSON**
//! （`{"errors":[...]}`，不裹 `Ro`）——IEH 回调协议只认这个形态。

use crate::dto::{AdmImportPreviewDto, AdmImportRunDto, AdmImportTemplateDto};
use crate::svc::{AdmImportSvc, ImportCallbackAck, ImportCallbackBatch, MAX_UPLOAD_BYTES};
use crate::vo::{
    AdmImportPreviewVo, AdmImportRunStatusVo, AdmImportRunVo, AdmImportTemplateVo,
    AdmImportUploadVo,
};
use crate::web::auth::current_user_id;
use axum::body::Body;
use axum::debug_handler;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Json, Multipart, Path};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use robotech::api::Ro;
use robotech::web::CtrlError;

fn operator_id(headers: &HeaderMap) -> Result<u64, CtrlError> {
    current_user_id(headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))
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

/// # 生成导入模板
#[utoipa::path(
    post,
    path = "/adm/import/template",
    request_body = AdmImportTemplateDto,
    responses((status = OK, body = Ro<AdmImportTemplateVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn import_template(
    headers: HeaderMap,
    dto: Result<Json<AdmImportTemplateDto>, JsonRejection>,
) -> Result<impl IntoResponse, CtrlError> {
    let Json(dto) = match dto {
        Ok(payload) => payload,
        Err(rejection) => return Ok(rejection.into_response()),
    };
    let user_id = operator_id(&headers)?;
    let vo = AdmImportSvc::template(dto, user_id).await?;
    Ok(Json(Ro::success("ok".to_string()).extra(Some(vo))).into_response())
}

/// # 上传导入源文件
#[utoipa::path(
    post,
    path = "/adm/import/upload",
    request_body(content = String, content_type = "multipart/form-data", description = "字段名 file"),
    responses((status = OK, body = Ro<AdmImportUploadVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn import_upload(
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<Ro<AdmImportUploadVo>>, CtrlError> {
    let user_id = operator_id(&headers)?;
    let mut file_name: Option<String> = None;
    let mut bytes: Option<Vec<u8>> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|error| CtrlError::Runtime(anyhow::anyhow!("读取上传表单失败：{error}")))?
    {
        if field.name() != Some("file") {
            continue;
        }
        file_name = field.file_name().map(str::to_string);
        let data = field
            .bytes()
            .await
            .map_err(|error| CtrlError::Runtime(anyhow::anyhow!("读取上传文件失败：{error}")))?;
        if data.len() > MAX_UPLOAD_BYTES {
            return Err(CtrlError::Runtime(anyhow::anyhow!(
                "上传文件不能超过 {}MB",
                MAX_UPLOAD_BYTES / 1024 / 1024
            )));
        }
        bytes = Some(data.to_vec());
    }
    let Some(bytes) = bytes else {
        return Err(CtrlError::Runtime(anyhow::anyhow!("缺少 file 字段")));
    };
    let vo = AdmImportSvc::upload(file_name.as_deref().unwrap_or_default(), bytes, user_id).await?;
    Ok(Json(Ro::success("ok".to_string()).extra(Some(vo))))
}

/// # 导入预览
#[utoipa::path(
    post,
    path = "/adm/import/preview",
    request_body = AdmImportPreviewDto,
    responses((status = OK, body = Ro<AdmImportPreviewVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn import_preview(
    headers: HeaderMap,
    dto: Result<Json<AdmImportPreviewDto>, JsonRejection>,
) -> Result<impl IntoResponse, CtrlError> {
    let Json(dto) = match dto {
        Ok(payload) => payload,
        Err(rejection) => return Ok(rejection.into_response()),
    };
    let user_id = operator_id(&headers)?;
    let vo = AdmImportSvc::preview(dto, user_id).await?;
    Ok(Json(Ro::success("ok".to_string()).extra(Some(vo))).into_response())
}

/// # 发起导入
#[utoipa::path(
    post,
    path = "/adm/import/run",
    request_body = AdmImportRunDto,
    responses((status = OK, body = Ro<AdmImportRunVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn import_run(
    headers: HeaderMap,
    dto: Result<Json<AdmImportRunDto>, JsonRejection>,
) -> Result<impl IntoResponse, CtrlError> {
    let Json(dto) = match dto {
        Ok(payload) => payload,
        Err(rejection) => return Ok(rejection.into_response()),
    };
    let user_id = operator_id(&headers)?;
    let vo = AdmImportSvc::run(dto, user_id).await?;
    Ok(Json(Ro::success("ok".to_string()).extra(Some(vo))).into_response())
}

/// # 查询导入执行状态
#[utoipa::path(
    get,
    path = "/adm/import/run/{id}",
    params(("id" = u64, Path, description = "导入执行编号")),
    responses((status = OK, body = Ro<AdmImportRunStatusVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn import_run_status(
    headers: HeaderMap,
    Path(id): Path<u64>,
) -> Result<Json<Ro<AdmImportRunStatusVo>>, CtrlError> {
    let user_id = operator_id(&headers)?;
    let vo = AdmImportSvc::run_status(id, user_id).await?;
    Ok(Json(Ro::success("ok".to_string()).extra(Some(vo))))
}

/// # 下载导入行级错误报告
#[utoipa::path(
    get,
    path = "/adm/import/run/{id}/errors/download",
    params(("id" = u64, Path, description = "导入执行编号")),
    responses((status = OK, description = "CSV 文件流", body = Vec<u8>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn import_run_errors(
    headers: HeaderMap,
    Path(id): Path<u64>,
) -> Result<Response, CtrlError> {
    let user_id = operator_id(&headers)?;
    let file = AdmImportSvc::download_errors(id, user_id).await?;
    let mut response = Response::new(Body::from(file.bytes)).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&file.content_type)
            .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&content_disposition(&file.file_name))
            .unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );
    Ok(response)
}

/// # IEH 导入批量回调（无登录态，凭 token 鉴权，裸 JSON 应答）
#[utoipa::path(
    post,
    path = "/adm/import/callback/{token}",
    params(("token" = String, Path, description = "回调令牌")),
    request_body = ImportCallbackBatch,
    responses((status = OK, body = ImportCallbackAck))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn import_callback(
    Path(token): Path<String>,
    payload: Result<Json<ImportCallbackBatch>, JsonRejection>,
) -> Response {
    let Json(batch) = match payload {
        Ok(batch) => batch,
        Err(_) => {
            return (StatusCode::BAD_REQUEST, "回调请求体不是合法 JSON").into_response();
        }
    };
    let ack = AdmImportSvc::callback(&token, batch).await;
    Json(ack).into_response()
}
