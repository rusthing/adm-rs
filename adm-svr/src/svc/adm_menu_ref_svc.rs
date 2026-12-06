//! # 聚合应用菜单引用服务
//!
//! 聚合应用（`adm_app.kind = 2`）的菜单不靠人一行行填，靠「引用」：把别的应用
//! （`kind = 1`）某棵子树 / 某个目录 / 某个叶子摘进门户，`path` / `component` /
//! `link_type` / `icon` / `keep_alive` 按来源**快照**，`name` / `tree_code` 归门户自己。
//!
//! 三个入口，职责不重叠：
//!
//! - [`AdmMenuRefSvc::add`]：装配一行。同一事务里做完全部校验再写入，校验不通过
//!   就什么都不留——半装配的引用行在门户里就是一个点进去 404 的死链。
//! - [`AdmMenuRefSvc::resync`]：按来源纠偏。来源改了路径、换了图标、被停用，
//!   快照不会自己跟着变；这里把快照拉回一致，来源不可用的行停用而不删除。
//! - [`AdmMenuRefSvc::check`]：只读巡检，返回需要人看一眼的行（来源没了 / 快照过期）。
//!
//! 为什么引用行不让通用 CRUD 写：`adm_menu` 的 CRUD 是宏生成的，`before_save`
//! 拿不到数据库连接，校验不了来源；即便校验了，「快照字段由服务端强制覆盖」这条
//! 规则也会被 `upsert` 绕过去。所以 `dto.ref_menu_id` 标了 `#[fill_by_svc]`，
//! 通用接口根本写不进这个值，引用行只能从这里进来。

use crate::dto::{AdmMenuRefAddDto, AdmMenuRefResyncDto};
use crate::mo::{adm_app, adm_menu};
use crate::svc::SORT_MENU;
use crate::vo::{AdmMenuRefCheckItemVo, AdmMenuRefResyncVo, AdmMenuVo};
use robotech::dao::sort::{next_child_code, tree_lock};
use robotech::dao::{DaoError, begin_transaction, commit_transaction};
use robotech::db::get_db_conn;
use robotech::svc::SvcError;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, PaginatorTrait, QueryFilter,
    QueryOrder, Set,
};
use std::collections::HashMap;
use wheel_rs::time_utils::now_ms;

/// 应用类型：独立应用（菜单树就是它的路由表）
const APP_KIND_STANDALONE: i16 = 1;
/// 应用类型：聚合应用（菜单是拼出来的入口集合）
const APP_KIND_PORTAL: i16 = 2;

/// # 聚合应用菜单引用服务
pub struct AdmMenuRefSvc;

impl AdmMenuRefSvc {
    /// # 装配一行引用
    ///
    /// 校验顺序与设计文档 §3.3 一致：门户必须是聚合应用 → 来源必须属于独立应用且
    /// 自身不是引用行（深度固定 1）→ 两边端类型相同 → 来源启用 → 门户里没有同路径入口
    /// → 父目录存在、编码不撞。全部通过才在同一个事务里生成 `tree_code` 并插入。
    pub async fn add(dto: AdmMenuRefAddDto, operator_id: u64) -> Result<AdmMenuVo, SvcError> {
        let db = get_db_conn()?;
        let tx = begin_transaction(db.as_ref()).await?;

        let Some(portal) = adm_app::Entity::find_by_id(dto.app_id as i64)
            .one(&tx)
            .await
            .map_err(DaoError::parse_db_err)?
        else {
            return Err(SvcError::NotFound(format!("应用 {} 不存在", dto.app_id)));
        };
        if portal.kind != APP_KIND_PORTAL {
            return Err(invalid("只有聚合应用（kind = 2）才能装配引用菜单"));
        }

        let Some(source) = adm_menu::Entity::find_by_id(dto.ref_menu_id as i64)
            .one(&tx)
            .await
            .map_err(DaoError::parse_db_err)?
        else {
            return Err(SvcError::NotFound(format!(
                "来源菜单 {} 不存在",
                dto.ref_menu_id
            )));
        };
        let Some(source_app) = adm_app::Entity::find_by_id(source.app_id)
            .one(&tx)
            .await
            .map_err(DaoError::parse_db_err)?
        else {
            return Err(SvcError::NotFound("来源菜单所属应用不存在".to_string()));
        };
        if source_app.kind != APP_KIND_STANDALONE {
            return Err(invalid(
                "来源菜单必须属于独立应用，聚合应用的菜单不能再被引用",
            ));
        }
        if source.ref_menu_id.is_some() {
            return Err(invalid(
                "来源菜单本身已经是引用行，引用深度固定为 1，不做链式引用",
            ));
        }
        if !source.enabled {
            return Err(invalid("来源菜单已停用，不能装配成入口"));
        }
        if source_app.client_type != portal.client_type {
            return Err(invalid("来源应用与聚合应用的端类型不同，跨端引用没有意义"));
        }

        // 门户里同一条路径只留一个入口：两行指向同一个页面，用户点哪个都对，
        // 但侧栏里会出现两个同名项，且权限绑定时不知道该绑哪一个。
        let duplicated = adm_menu::Entity::find()
            .filter(adm_menu::Column::AppId.eq(portal.id))
            .filter(adm_menu::Column::Path.eq(source.path.clone()))
            .count(&tx)
            .await
            .map_err(DaoError::parse_db_err)?;
        if duplicated > 0 {
            return Err(invalid(format!(
                "本应用里已经有指向 `{}` 的入口，同一条路径只装配一次",
                source.path
            )));
        }

        let parent_code = dto
            .parent_code
            .as_deref()
            .map(str::trim)
            .filter(|code| !code.is_empty());
        if let Some(parent) = parent_code {
            let exists = adm_menu::Entity::find()
                .filter(adm_menu::Column::AppId.eq(portal.id))
                .filter(adm_menu::Column::TreeCode.eq(parent))
                .count(&tx)
                .await
                .map_err(DaoError::parse_db_err)?;
            if exists == 0 {
                return Err(invalid(format!("父目录 `{parent}` 不在本应用里")));
            }
        }

        let code = dto
            .code
            .as_deref()
            .map(str::trim)
            .filter(|code| !code.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("ref_{}", source.code));
        let code_exists = adm_menu::Entity::find()
            .filter(adm_menu::Column::AppId.eq(portal.id))
            .filter(adm_menu::Column::Code.eq(code.clone()))
            .count(&tx)
            .await
            .map_err(DaoError::parse_db_err)?;
        if code_exists > 0 {
            return Err(invalid(format!("编码 `{code}` 在本应用里已被占用")));
        }

        let name = dto
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| source.name.clone());

        // 树编码必须串行生成：并发的两次装配会抢到同一段空位。
        tree_lock(&tx, &SORT_MENU).await?;
        let tree_code =
            next_child_code(&tx, &SORT_MENU, Some(portal.id), parent_code.unwrap_or("")).await?;

        let now = now_ms() as i64;
        let id = idworker::next_id()? as i64;
        let active = adm_menu::ActiveModel {
            id: Set(id),
            app_id: Set(portal.id),
            tree_code: Set(tree_code),
            code: Set(code),
            name: Set(name),
            // 以下五个字段是快照：写入时按来源强制覆盖，调用方无从干预
            path: Set(source.path.clone()),
            component: Set(source.component.clone()),
            link_type: Set(source.link_type),
            ref_menu_id: Set(Some(source.id)),
            icon: Set(source.icon.clone()),
            keep_alive: Set(source.keep_alive),
            visible: Set(true),
            remark: Set(Some(format!("引用自 {}", source_app.code))),
            enabled: Set(true),
            creater_id: Set(operator_id as i64),
            create_ms: Set(now),
            updater_id: Set(operator_id as i64),
            update_ms: Set(now),
        };
        adm_menu::Entity::insert(active)
            .exec(&tx)
            .await
            .map_err(DaoError::parse_db_err)?;
        commit_transaction(tx).await?;

        let model = adm_menu::Entity::find_by_id(id)
            .one(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?
            .ok_or_else(|| SvcError::NotFound("装配后未找到引用行".to_string()))?;
        Ok(model.into())
    }

    /// # 按来源纠偏
    ///
    /// 来源可用时把五个快照字段拉回一致；来源不可用（删除 / 停用 / 隐藏 / 自身是
    /// 引用行 / 所属应用停用）时把引用行 `enabled = false`，**不删除**：删掉的话
    /// 门户的目录结构会跟着塌，而且管理员回来修复来源时无从知道原来摘了哪些。
    pub async fn resync(
        dto: AdmMenuRefResyncDto,
        operator_id: u64,
    ) -> Result<AdmMenuRefResyncVo, SvcError> {
        let db = get_db_conn()?;
        let rows = Self::load_ref_rows(db.as_ref(), dto.app_id, dto.id).await?;
        if rows.is_empty() {
            return Ok(AdmMenuRefResyncVo::default());
        }
        let sources = Self::load_sources(db.as_ref(), &rows).await?;
        let now = now_ms() as i64;

        let mut result = AdmMenuRefResyncVo {
            checked: rows.len() as u64,
            ..Default::default()
        };
        for row in rows {
            let state = Self::source_state(&sources, row.ref_menu_id);
            if state != "ok" {
                if row.enabled {
                    let mut active: adm_menu::ActiveModel = row.into();
                    active.enabled = Set(false);
                    active.updater_id = Set(operator_id as i64);
                    active.update_ms = Set(now);
                    active
                        .update(db.as_ref())
                        .await
                        .map_err(DaoError::parse_db_err)?;
                    result.disabled += 1;
                }
                continue;
            }
            let source = sources.source_of(row.ref_menu_id);
            if Self::snapshot_diff(&row, source).is_empty() {
                continue;
            }
            let mut active: adm_menu::ActiveModel = row.into();
            active.path = Set(source.path.clone());
            active.component = Set(source.component.clone());
            active.link_type = Set(source.link_type);
            active.icon = Set(source.icon.clone());
            active.keep_alive = Set(source.keep_alive);
            active.updater_id = Set(operator_id as i64);
            active.update_ms = Set(now);
            active
                .update(db.as_ref())
                .await
                .map_err(DaoError::parse_db_err)?;
            result.updated += 1;
        }
        Ok(result)
    }

    /// # 巡检
    ///
    /// 只返回「需要人看一眼」的行：来源不可用的，和快照与来源不一致的。
    /// 全部健康的引用行不返回——巡检结果里塞满 ok 就等于没有巡检。
    pub async fn check(app_id: Option<u64>) -> Result<Vec<AdmMenuRefCheckItemVo>, SvcError> {
        let db = get_db_conn()?;
        let rows = Self::load_ref_rows(db.as_ref(), app_id, None).await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let sources = Self::load_sources(db.as_ref(), &rows).await?;
        let apps = Self::load_apps(db.as_ref()).await?;

        let mut items = Vec::new();
        for row in rows {
            let state = Self::source_state(&sources, row.ref_menu_id);
            let drift = if state == "ok" {
                Self::snapshot_diff(&row, sources.source_of(row.ref_menu_id))
            } else {
                Vec::new()
            };
            if state == "ok" && drift.is_empty() {
                continue;
            }
            items.push(AdmMenuRefCheckItemVo {
                id: row.id as u64,
                app_id: row.app_id as u64,
                app_code: apps
                    .get(&row.app_id)
                    .map(|app| app.code.clone())
                    .unwrap_or_default(),
                code: row.code.clone(),
                name: row.name.clone(),
                path: row.path.clone(),
                ref_menu_id: row.ref_menu_id.unwrap_or_default() as u64,
                ref_menu_code: sources
                    .menus
                    .get(&row.ref_menu_id.unwrap_or_default())
                    .map(|source| source.code.clone()),
                source_state: state.to_string(),
                drift,
            });
        }
        Ok(items)
    }

    /// # 引用行（`ref_menu_id` 非空）列表
    async fn load_ref_rows(
        db: &DatabaseConnection,
        app_id: Option<u64>,
        id: Option<u64>,
    ) -> Result<Vec<adm_menu::Model>, SvcError> {
        let mut query = adm_menu::Entity::find()
            .filter(adm_menu::Column::RefMenuId.is_not_null())
            .order_by_asc(adm_menu::Column::AppId)
            .order_by_asc(adm_menu::Column::TreeCode);
        if let Some(app_id) = app_id {
            query = query.filter(adm_menu::Column::AppId.eq(app_id as i64));
        }
        if let Some(id) = id {
            query = query.filter(adm_menu::Column::Id.eq(id as i64));
        }
        Ok(query.all(db).await.map_err(DaoError::parse_db_err)?)
    }

    /// # 批量取来源菜单与来源应用
    async fn load_sources(
        db: &DatabaseConnection,
        rows: &[adm_menu::Model],
    ) -> Result<SourceMap, SvcError> {
        let ids: Vec<i64> = rows.iter().filter_map(|row| row.ref_menu_id).collect();
        let menus: HashMap<i64, adm_menu::Model> = if ids.is_empty() {
            HashMap::new()
        } else {
            adm_menu::Entity::find()
                .filter(adm_menu::Column::Id.is_in(ids))
                .all(db)
                .await
                .map_err(DaoError::parse_db_err)?
                .into_iter()
                .map(|menu| (menu.id, menu))
                .collect()
        };
        let app_ids: Vec<i64> = menus.values().map(|menu| menu.app_id).collect();
        let apps: HashMap<i64, adm_app::Model> = if app_ids.is_empty() {
            HashMap::new()
        } else {
            adm_app::Entity::find()
                .filter(adm_app::Column::Id.is_in(app_ids))
                .filter(adm_app::Column::Enabled.eq(true))
                .filter(adm_app::Column::Kind.eq(APP_KIND_STANDALONE))
                .all(db)
                .await
                .map_err(DaoError::parse_db_err)?
                .into_iter()
                .map(|app| (app.id, app))
                .collect()
        };
        Ok(SourceMap { menus, apps })
    }

    async fn load_apps(db: &DatabaseConnection) -> Result<HashMap<i64, adm_app::Model>, SvcError> {
        Ok(adm_app::Entity::find()
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?
            .into_iter()
            .map(|app| (app.id, app))
            .collect())
    }

    /// # 来源可用性
    ///
    /// 与 `/adm/auth/me` 的过滤口径保持一致，否则「巡检说没问题、侧栏却不显示」
    /// 会变成两套事实。
    fn source_state<'a>(sources: &'a SourceMap, ref_menu_id: Option<i64>) -> &'a str {
        let Some(ref_menu_id) = ref_menu_id else {
            return "missing";
        };
        let Some(source) = sources.menus.get(&ref_menu_id) else {
            return "missing";
        };
        if source.ref_menu_id.is_some() {
            return "chained";
        }
        if !sources.apps.contains_key(&source.app_id) {
            return "absent-app";
        }
        if !source.enabled {
            return "disabled";
        }
        if !source.visible {
            return "hidden";
        }
        "ok"
    }

    /// # 快照与来源的差异字段
    fn snapshot_diff(row: &adm_menu::Model, source: &adm_menu::Model) -> Vec<String> {
        let mut drift = Vec::new();
        if row.path != source.path {
            drift.push("path".to_string());
        }
        if row.component != source.component {
            drift.push("component".to_string());
        }
        if row.link_type != source.link_type {
            drift.push("linkType".to_string());
        }
        if row.icon != source.icon {
            drift.push("icon".to_string());
        }
        if row.keep_alive != source.keep_alive {
            drift.push("keepAlive".to_string());
        }
        drift
    }
}

/// 来源菜单与来源应用
struct SourceMap {
    menus: HashMap<i64, adm_menu::Model>,
    apps: HashMap<i64, adm_app::Model>,
}

impl SourceMap {
    /// 取来源菜单；调用方必须先用 [`AdmMenuRefSvc::source_state`] 确认状态是 `ok`。
    fn source_of(&self, ref_menu_id: Option<i64>) -> &adm_menu::Model {
        &self.menus[&ref_menu_id.unwrap_or_default()]
    }
}

fn invalid(message: impl Into<String>) -> SvcError {
    let mut error = validator::ValidationError::new("adm_menu_ref");
    error.message = Some(std::borrow::Cow::Owned(message.into()));
    SvcError::Validation(error)
}
