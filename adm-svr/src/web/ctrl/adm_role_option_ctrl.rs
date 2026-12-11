//! # 桌面布局角色选项（只读）
//!
//! 这是桌面布局编辑器的专用最小接口，不等同于完整角色列表：
//! 只返回启用角色的 id/name/sortOrder，并且调用方必须持有“桌面布局/query”。

use adm_api::vo::AdmRoleOptionVo;
use axum::debug_handler;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use robotech::api::Ro;
use robotech::web::CtrlError;

use crate::cst::ADM_CODE_FORBIDDEN;
use crate::svc::AdmRoleSvc;

const OPTIONS_URN: &str = "GET:/adm/role/options/desktop-layout";

#[utoipa::path(
    get,
    path = "/adm/role/options/desktop-layout",
    params(("X-User-Id" = String, Header, description = "当前用户 ID")),
    responses((status = OK, body = Ro<Vec<AdmRoleOptionVo>>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn desktop_layout_options() -> Result<Response, CtrlError> {
    if !AdmRoleSvc::current_has_urn(OPTIONS_URN).await? {
        return Ok(forbidden().into_response());
    }
    let roles = AdmRoleSvc::desktop_layout_options().await?;
    Ok(Json(Ro::success("获取桌面布局角色选项成功".to_string()).extra(Some(roles)))
        .into_response())
}

fn forbidden() -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(
            Ro::<()>::warn("没有该操作的权限".to_string())
                .code(Some(ADM_CODE_FORBIDDEN.to_string()))
                .detail(Some(format!("缺少权限点 {OPTIONS_URN}（查询桌面布局）"))),
        ),
    )
        .into_response()
}
