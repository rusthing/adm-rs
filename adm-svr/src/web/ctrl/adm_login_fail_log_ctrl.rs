//! 登录失败日志只读查询。
//!
//! 不使用 `#[ctrl]` 生成整套 CRUD：审计日志不允许新增、修改、删除，
//! 前端也只需要 `search/page` 一个分页检索端点。

use crate::svc::AdmLoginFailLogSvc;
use crate::vo::AdmLoginFailLogVo;
use axum::Json;
use axum::extract::Query;
use robotech::api::{PageRx, Ro};
use robotech::dao::SearchParams;
use robotech::web::CtrlError;
use sea_orm::DatabaseConnection;
use std::collections::HashMap;

#[utoipa::path(
    get,
    path = "/adm/login-fail-log/search/page",
    responses(
        (status = OK, body = Ro<PageRx<AdmLoginFailLogVo>>)
    )
)]
pub async fn search_page(
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<Ro<PageRx<AdmLoginFailLogVo>>>, CtrlError> {
    let params = SearchParams::from_query(&query);
    let ro = AdmLoginFailLogSvc::search_page::<DatabaseConnection>(params, None).await?;
    Ok(Json(ro))
}
