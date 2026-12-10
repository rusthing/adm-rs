//! # 聚合应用菜单引用控制器
//!
//! 三个手写处理器，理由与 [`adm_app_directory_ctrl`](crate::web::ctrl::adm_app_directory_ctrl)
//! 一样：`#[ctrl]` 宏生成的是「一张表一套 CRUD」，装配引用行需要跨表校验 + 事务，
//! 塞进宏里会和它的 `before_save` 签名打架（那个钩子拿不到连接）。
//!
//! 路由挂在统一鉴权层下，操作者取自 `X-User-Id`。

use crate::dto::{
    AdmMenuRefAddDto, AdmMenuRefCheckQuery, AdmMenuRefImportDto, AdmMenuRefResyncDto,
};
use crate::svc::AdmMenuRefSvc;
use crate::vo::{AdmMenuRefCheckItemVo, AdmMenuRefImportVo, AdmMenuRefResyncVo, AdmMenuVo};
use crate::web::auth::current_user_id;
use axum::debug_handler;
use axum::extract::Query;
use axum::http::HeaderMap;
use axum::response::Json;
use robotech::api::Ro;
use robotech::web::CtrlError;

/// # 装配一个引用入口
///
/// 把别的应用（`kind = 1`）的一个菜单摘进聚合应用（`kind = 2`）的侧栏。
/// `path` / `component` / `link_type` / `icon` / `keep_alive` 由服务端按来源快照，
/// 调用方传这些字段无效；`name` 与 `tree_code` 归门户自己，可以改名、可以重排。
///
/// ## 请求头
/// * `X-User-Id` - 由鉴权中间件写入
///
/// ## 请求体
/// * `AdmMenuRefAddDto` - 门户应用、来源菜单、可选父目录 / 编码 / 名称
///
/// ## 返回值
/// * `Ro<AdmMenuVo>` - 新建的引用行
#[utoipa::path(
    post,
    path = "/adm/menu/ref",
    request_body = AdmMenuRefAddDto,
    responses((status = OK, body = Ro<AdmMenuVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn add(
    headers: HeaderMap,
    Json(dto): Json<AdmMenuRefAddDto>,
) -> Result<Json<Ro<AdmMenuVo>>, CtrlError> {
    let operator_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    let menu = AdmMenuRefSvc::add(dto, operator_id).await?;
    Ok(Json(
        Ro::success("装配引用菜单成功".to_string()).extra(Some(menu)),
    ))
}

/// # 批量装配
///
/// 把一个来源应用的若干子树整体摘进门户：`subtree` 保留层级（源目录生成目录引用行），
/// `flat` 只取叶子并全部挂在 `parentCode` 下。重复执行幂等（已装配的跳过），
/// 返回里给出跳过明细与「装配出来但没绑 perm」的裸入口清单。
///
/// ## 请求体
/// * `AdmMenuRefImportDto` - 门户应用、来源应用编码、源子树根、父目录、模式
///
/// ## 返回值
/// * `Ro<AdmMenuRefImportVo>` - 新建 / 跳过数量与明细
#[utoipa::path(
    post,
    path = "/adm/menu/ref/import",
    request_body = AdmMenuRefImportDto,
    responses((status = OK, body = Ro<AdmMenuRefImportVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn import(
    headers: HeaderMap,
    Json(dto): Json<AdmMenuRefImportDto>,
) -> Result<Json<Ro<AdmMenuRefImportVo>>, CtrlError> {
    let operator_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    let result = AdmMenuRefSvc::import(dto, operator_id).await?;
    Ok(Json(
        Ro::success("装配引用菜单完成".to_string()).extra(Some(result)),
    ))
}

/// # 按来源纠偏
///
/// 来源改了路径 / 图标，或来源被停用、删除之后，把引用行拉回一致：
/// 快照能对齐的对齐，来源不可用的停用（不删除）。
///
/// ## 请求体
/// * `AdmMenuRefResyncDto` - `appId`（整个门户）或 `id`（单行），都不传则全量
///
/// ## 返回值
/// * `Ro<AdmMenuRefResyncVo>` - 扫描数、纠正数、停用数
#[utoipa::path(
    post,
    path = "/adm/menu/ref/resync",
    request_body = AdmMenuRefResyncDto,
    responses((status = OK, body = Ro<AdmMenuRefResyncVo>))
)]
#[debug_handler]
#[allow(clippy::result_large_err)]
pub async fn resync(
    headers: HeaderMap,
    Json(dto): Json<AdmMenuRefResyncDto>,
) -> Result<Json<Ro<AdmMenuRefResyncVo>>, CtrlError> {
    let operator_id =
        current_user_id(&headers).map_err(|detail| CtrlError::Runtime(anyhow::anyhow!(detail)))?;
    let result = AdmMenuRefSvc::resync(dto, operator_id).await?;
    Ok(Json(
        Ro::success("纠偏完成".to_string()).extra(Some(result)),
    ))
}

/// # 引用巡检
///
/// 只返回需要处理的行：来源已删除 / 停用 / 隐藏 / 自身是引用行 / 所属应用停用，
/// 以及快照与来源不一致的行。全部健康时返回空数组。
///
/// ## 查询参数
/// * `appId` - 只看某个应用，缺省看全部
///
/// ## 返回值
/// * `Ro<Vec<AdmMenuRefCheckItemVo>>` - 问题行清单
#[utoipa::path(
    get,
    path = "/adm/menu/ref/check",
    params(("appId" = Option<u64>, Query, description = "只看某个应用")),
    responses((status = OK, body = Ro<Vec<AdmMenuRefCheckItemVo>>))
)]
#[allow(clippy::result_large_err)]
pub async fn check(
    Query(query): Query<AdmMenuRefCheckQuery>,
) -> Result<Json<Ro<Vec<AdmMenuRefCheckItemVo>>>, CtrlError> {
    let items = AdmMenuRefSvc::check(query.app_id).await?;
    Ok(Json(Ro::success("巡检完成".to_string()).extra(Some(items))))
}
