//! # 用户批量启停控制器
//!
//! `POST /adm/user/batch-enabled`：一次启用或停用多个账号。

use crate::dto::AdmUserBatchEnabledDto;
use crate::svc::AdmUserSvc;
use crate::vo::AdmUserBatchEnabledVo;
use crate::web::auth::current_user_id;
use axum::Json;
use axum::debug_handler;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use robotech::api::Ro;
use robotech::web::CtrlError;

#[utoipa::path(
    post,
    path = "/adm/user/batch-enabled",
    request_body = AdmUserBatchEnabledDto,
    responses((status = OK, body = Ro<AdmUserBatchEnabledVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn batch_enabled(
    headers: HeaderMap,
    dto: Result<Json<AdmUserBatchEnabledDto>, JsonRejection>,
) -> Result<Response, CtrlError> {
    let Json(dto) = match dto {
        Ok(payload) => payload,
        Err(rejection) => return Ok(rejection.into_response()),
    };
    let operator_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    Ok(Json(AdmUserSvc::batch_set_enabled(dto, operator_id).await?).into_response())
}
