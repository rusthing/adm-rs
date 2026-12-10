//! # 应用目录控制器（只读）
//!
//! 单独一个模块而不是塞进 [`AdmAppCtrl`](crate::web::ctrl::adm_app_ctrl)：
//! `#[ctrl]` 宏会在模块里引入 `Ro` / `CtrlError` / `AdmAppSvc` 一整套名字，
//! 手写处理器再 `use` 一遍就是重复定义（E0252）。CRUD 走宏、目录走手写，
//! 两条路各自一个模块，谁都不影响谁。

use crate::svc::AdmAppSvc;
use crate::vo::AdmAppDirectoryVo;
use axum::debug_handler;
use axum::extract::Query;
use axum::response::Json;
use robotech::api::Ro;
use robotech::web::CtrlError;
use serde::Deserialize;
use validator::ValidationError;

/// # 应用目录查询参数
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdmAppDirectoryQuery {
    /// 端类型；缺省返回全部端
    pub client_type: Option<i16>,
}

/// # 应用目录（只读）
///
/// 消费方（uiam 桌面壳、移动端 App）启动时拉一次，决定桌面上有哪些图标、
/// 点开去哪个地址。**只返回当前角色可见的启用行**（`adm_role_app_scope`
/// 白名单，没配则全部），按 `sort_order` 升序、`id` 兜底，顺序稳定不抖动。
///
/// 与 CRUD 的 `/adm/app/list` 的区别不是字段多少，而是语义：这里不含审计列、
/// 不含停用行，消费方拿到就能直接渲染，不需要再判一次 `enabled`。
///
/// 鉴权与 CRUD 一致：浏览器带 `adm_auth_token` Cookie，服务间调用带 Bearer，
/// 网关侧按服务名前缀 `/adm-rs-svr` 转发并剥掉第一段。
#[utoipa::path(
    get,
    path = "/adm/app/directory",
    params(
        ("clientType" = Option<i16>, Query, description = "端类型：1-web、2-移动端、3-平板端、4-桌面客户端；缺省返回全部端"),
        ("X-User-Id" = String, Header, description = "当前用户 ID")
    ),
    responses((status = OK, body = Ro<Vec<AdmAppDirectoryVo>>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn directory(
    Query(query): Query<AdmAppDirectoryQuery>,
) -> Result<Json<Ro<Vec<AdmAppDirectoryVo>>>, CtrlError> {
    // 端类型只有字典里那四个值。写错时不走「未指定」的兜底——那样会悄悄返回全量，
    // 消费方以为在拉移动端、实际拿的是 web 端。直接 400。
    if let Some(client_type) = query.client_type
        && !(1..=4).contains(&client_type)
    {
        return Err(CtrlError::Validation(
            ValidationError::new("invalid_client_type")
                .with_message("端类型只能是 1-web、2-移动端、3-平板端、4-桌面客户端".into()),
        ));
    }
    let apps = AdmAppSvc::directory(query.client_type).await?;
    Ok(Json(
        Ro::success("获取应用目录成功".to_string()).extra(Some(apps)),
    ))
}
