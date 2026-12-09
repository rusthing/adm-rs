use crate::vo::AdmLoginUserDirectoryVo;
use robotech::macros::ctrl;

/// # 登录日志控制器（CRUD）
///
/// 路由前缀 `/adm/login-log`，只注册宏生成的查询接口，日志不允许写入。
#[ctrl]
struct AdmLoginLogCtrl;

/// 登录日志页专用的最小用户/人员/组织目录。
#[utoipa::path(
    get,
    path = "/adm/login-log/user-directory",
    responses((status = OK, body = Ro<AdmLoginUserDirectoryVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn user_directory() -> Result<axum::Json<Ro<AdmLoginUserDirectoryVo>>, CtrlError> {
    let directory = AdmLoginLogSvc::user_directory().await?;
    Ok(axum::Json(
        Ro::success("查询成功".to_string()).extra(Some(directory)),
    ))
}
