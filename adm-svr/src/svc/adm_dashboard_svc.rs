//! # 角色首页配置服务
//!
//! 职责边界（最终口径）：
//! - 只读写 `adm_dashboard` + `adm_dashboard_widget`（角色级或全局）
//! - 按角色优先级选出当前用户生效的配置
//! - 提供 adm 自身域的 widget 数据端点
//!
//! adm-svr **不做 BFF 聚合、不转发 token、不探测下游健康**：前端通过 gatex
//! 网关并行直连各服务；鉴权、路由、限流、降级由网关统一负责。
//! 角色可见范围拆成 `adm_role_realm_scope` / `adm_role_org_scope` /
//! `adm_role_app_scope` 三张表：只管可见范围（白名单），不管功能权限；
//! 强制过滤由 `crate::svc::adm_data_scope` 在 DAO 层统一注入。

use crate::dto::AdmDashboardSaveDto;
use crate::mo::{
    adm_app, adm_dashboard, adm_dashboard_widget, adm_menu, adm_perm, adm_perm_urn, adm_role,
    adm_role_app_scope, adm_role_menu, adm_role_org_scope, adm_role_perm, adm_role_realm_scope,
    adm_role_user, adm_user, adm_widget_endpoint, adm_widget_type,
};
use crate::svc::adm_menu_ref_svc::APP_KIND_STANDALONE;
use crate::vo::{
    AdmDashboardVo, AdmDashboardWidgetVo, AdmNavMenuVo, AdmRoleScopeVo, AdmWidgetDataVo,
    AdmWidgetEndpointVo, AdmWidgetServiceVo, AdmWidgetTypeVo,
};
use robotech::dao::{DaoError, begin_transaction, commit_transaction};
use robotech::db::get_db_conn;
use robotech::svc::SvcError;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QueryOrder, Set,
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use wheel_rs::time_utils::now_ms;

const MAX_WIDGETS: usize = 50;

/// 当前用户上下文（首页配置与 adm 域 widget 数据端点共用）
#[derive(Debug, Clone)]
pub struct AdmDashboardUserContext {
    pub user_id: u64,
    pub user_name: String,
    pub roles: Vec<adm_role::Model>,
    pub perm_urns: Vec<String>,
    pub menus: Vec<NavMenu>,
    pub scopes: Vec<AdmRoleScopeVo>,
}

/// # 导航菜单行
///
/// `adm_menu` 的一行 + 引用行解析出来的来源应用信息。`/me` 和 adm 域 widget
/// 共用这份数据，来源应用只在这里查一次。
#[derive(Debug, Clone)]
pub struct NavMenu {
    pub menu: adm_menu::Model,
    /// 来源菜单所属应用（非引用行为空）
    pub ref_app_id: Option<i64>,
    /// 来源应用编码（非引用行为空）
    pub ref_app_code: Option<String>,
    /// 来源应用入口地址（非引用行为空）
    pub ref_app_home_url: Option<String>,
    /// 来源菜单编码（非引用行为空）
    pub ref_menu_code: Option<String>,
}

impl NavMenu {
    fn plain(menu: adm_menu::Model) -> Self {
        Self {
            menu,
            ref_app_id: None,
            ref_app_code: None,
            ref_app_home_url: None,
            ref_menu_code: None,
        }
    }
}

impl From<NavMenu> for AdmNavMenuVo {
    fn from(nav: NavMenu) -> Self {
        let menu = nav.menu;
        Self {
            id: menu.id as u64,
            app_id: menu.app_id as u64,
            tree_code: menu.tree_code,
            code: menu.code,
            name: menu.name,
            path: menu.path,
            component: menu.component,
            link_type: menu.link_type,
            ref_menu_id: menu.ref_menu_id.map(|id| id as u64),
            icon: menu.icon,
            keep_alive: menu.keep_alive,
            visible: menu.visible,
            remark: menu.remark,
            enabled: menu.enabled,
            creater_id: menu.creater_id as u64,
            create_ms: menu.create_ms as u64,
            updater_id: menu.updater_id as u64,
            update_ms: menu.update_ms as u64,
            ref_app_id: nav.ref_app_id.map(|id| id as u64),
            ref_app_code: nav.ref_app_code,
            ref_app_home_url: nav.ref_app_home_url,
            ref_menu_code: nav.ref_menu_code,
        }
    }
}

/// # 首页配置服务
pub struct AdmDashboardSvc;

impl AdmDashboardSvc {
    /// # 当前用户上下文
    ///
    /// 一次取出用户、角色、权限、可见菜单与角色可见范围；`/me`、生效配置和
    /// adm 域 widget 端点都复用这份逻辑，避免多套权限判断。
    pub async fn load_user_context(user_id: u64) -> Result<AdmDashboardUserContext, SvcError> {
        let db = get_db_conn()?;
        let user = adm_user::Entity::find_by_id(user_id as i64)
            .one(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?
            .ok_or_else(|| SvcError::NotFound(format!("用户 {user_id} 不存在")))?;

        let role_ids: Vec<i64> = adm_role_user::Entity::find()
            .filter(adm_role_user::Column::UserId.eq(user.id))
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?
            .into_iter()
            .map(|link| link.role_id)
            .collect();

        let roles = if role_ids.is_empty() {
            Vec::new()
        } else {
            adm_role::Entity::find()
                .filter(adm_role::Column::Id.is_in(role_ids))
                .filter(adm_role::Column::Enabled.eq(true))
                .order_by_asc(adm_role::Column::SortOrder)
                .order_by_asc(adm_role::Column::Id)
                .all(db.as_ref())
                .await
                .map_err(DaoError::parse_db_err)?
        };
        let active_role_ids: Vec<i64> = roles.iter().map(|role| role.id).collect();

        let menus = Self::load_menus(&active_role_ids, db.as_ref()).await?;
        let perms = Self::load_perms(&active_role_ids, db.as_ref()).await?;
        let perm_ids: Vec<i64> = perms.iter().map(|perm| perm.id).collect();
        let perm_urns = if perm_ids.is_empty() {
            Vec::new()
        } else {
            adm_perm_urn::Entity::find()
                .filter(adm_perm_urn::Column::PermId.is_in(perm_ids))
                .filter(adm_perm_urn::Column::Enabled.eq(true))
                .all(db.as_ref())
                .await
                .map_err(DaoError::parse_db_err)?
                .into_iter()
                .map(|row| row.urn)
                .collect()
        };
        let scopes = Self::load_scopes(&active_role_ids, &roles, db.as_ref()).await?;

        Ok(AdmDashboardUserContext {
            user_id: user.id as u64,
            user_name: user.name,
            roles,
            perm_urns,
            menus,
            scopes,
        })
    }

    pub(crate) async fn load_menus(
        role_ids: &[i64],
        db: &sea_orm::DatabaseConnection,
    ) -> Result<Vec<NavMenu>, SvcError> {
        if role_ids.is_empty() {
            return Ok(Vec::new());
        }
        let menu_ids: Vec<i64> = adm_role_menu::Entity::find()
            .filter(adm_role_menu::Column::RoleId.is_in(role_ids.to_vec()))
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?
            .into_iter()
            .map(|link| link.menu_id)
            .collect();
        if menu_ids.is_empty() {
            return Ok(Vec::new());
        }

        // 应用可见范围只做「能进哪些应用」的收窄，与 role_menu/role_perm 的功能
        // 授权取交集：配了 app_scope 才限制，没配则全部应用可见。
        let app_ids: Vec<i64> = adm_role_app_scope::Entity::find()
            .filter(adm_role_app_scope::Column::RoleId.is_in(role_ids.to_vec()))
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?
            .into_iter()
            .map(|link| link.app_id)
            .collect();
        // 停用应用在维护页以外一律不展示：它的菜单再启用也不下发。可见范围与「应用启用」取交集。
        let enabled_app_ids: Vec<i64> = adm_app::Entity::find()
            .filter(adm_app::Column::Enabled.eq(true))
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?
            .into_iter()
            .map(|app| app.id)
            .collect();
        let visible_app_ids: Vec<i64> = if app_ids.is_empty() {
            enabled_app_ids
        } else {
            app_ids
                .into_iter()
                .filter(|app_id| enabled_app_ids.contains(app_id))
                .collect()
        };
        if visible_app_ids.is_empty() {
            return Ok(Vec::new());
        }
        let menus = adm_menu::Entity::find()
            .filter(adm_menu::Column::Id.is_in(menu_ids))
            .filter(adm_menu::Column::AppId.is_in(visible_app_ids))
            .filter(adm_menu::Column::Enabled.eq(true))
            .filter(adm_menu::Column::Visible.eq(true))
            .order_by_asc(adm_menu::Column::TreeCode)
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?;
        let menus = Self::prune_under_hidden_ancestors(menus, db).await?;
        Self::expand_ref_menus(menus, db).await
    }

    /// # 展开引用行，并剔除「来源已不可用」的整段
    ///
    /// 引用行的 `path` / `component` / `link_type` 是写入时的快照，来源之后被停用、
    /// 隐藏甚至删掉，快照本身不会自己失效——所以每次下发都要按来源复核一遍：
    /// 来源不在、来源应用停用、来源自身被停用 / 隐藏 / 又是引用行（深度 > 1）时，
    /// 这一行连它的后代一起丢掉，绝不让用户点进一个必然 404 的入口，也不让子项
    /// 漂到侧栏顶层。这是设计文档里「/me 按来源过滤」的落点。
    async fn expand_ref_menus(
        menus: Vec<adm_menu::Model>,
        db: &sea_orm::DatabaseConnection,
    ) -> Result<Vec<NavMenu>, SvcError> {
        let ref_ids: Vec<i64> = menus.iter().filter_map(|menu| menu.ref_menu_id).collect();
        if ref_ids.is_empty() {
            return Ok(menus.into_iter().map(NavMenu::plain).collect());
        }
        let sources: HashMap<i64, adm_menu::Model> = adm_menu::Entity::find()
            .filter(adm_menu::Column::Id.is_in(ref_ids))
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?
            .into_iter()
            .map(|menu| (menu.id, menu))
            .collect();
        let app_ids: Vec<i64> = sources.values().map(|menu| menu.app_id).collect();
        let apps: HashMap<i64, adm_app::Model> = if app_ids.is_empty() {
            HashMap::new()
        } else {
            adm_app::Entity::find()
                .filter(adm_app::Column::Id.is_in(app_ids))
                .filter(adm_app::Column::Enabled.eq(true))
                // 来源必须是独立应用：应用被改成聚合应用后，它的菜单不再是页面入口，
                // 引用行的快照就失去了语义（与 `/ref/check` 的 `absent-app` 同一口径）。
                .filter(adm_app::Column::Kind.eq(APP_KIND_STANDALONE))
                .all(db)
                .await
                .map_err(DaoError::parse_db_err)?
                .into_iter()
                .map(|app| (app.id, app))
                .collect()
        };

        let mut dropped: Vec<(i64, String)> = Vec::new();
        for menu in &menus {
            let Some(ref_id) = menu.ref_menu_id else {
                continue;
            };
            let usable = sources.get(&ref_id).is_some_and(|source| {
                source.enabled
                    && source.visible
                    && source.ref_menu_id.is_none()
                    && apps.contains_key(&source.app_id)
            });
            if !usable {
                dropped.push((menu.app_id, menu.tree_code.clone()));
            }
        }
        let menus: Vec<adm_menu::Model> = menus
            .into_iter()
            .filter(|menu| {
                !dropped.iter().any(|(app_id, prefix)| {
                    menu.app_id == *app_id && menu.tree_code.starts_with(prefix.as_str())
                })
            })
            .collect();

        Ok(menus
            .into_iter()
            .map(|menu| {
                let Some(ref_id) = menu.ref_menu_id else {
                    return NavMenu::plain(menu);
                };
                let source = &sources[&ref_id];
                let app = &apps[&source.app_id];
                NavMenu {
                    ref_app_id: Some(app.id),
                    ref_app_code: Some(app.code.clone()),
                    ref_app_home_url: app.home_url.clone(),
                    ref_menu_code: Some(source.code.clone()),
                    menu,
                }
            })
            .collect())
    }

    /// # 剔除「祖先菜单已停用 / 隐藏」的菜单
    ///
    /// 父目录停用后，子菜单在侧栏里挂不到任何位置，下发它没有意义；停用主体也只应
    /// 在其维护页可见。祖先按 `(app_id, tree_code)` 判定，每层 3 位、整层对齐；
    /// 祖先不在结果里是因为角色没授权（中间层缺失是常态），**不算**停用，不能连坐。
    async fn prune_under_hidden_ancestors(
        menus: Vec<adm_menu::Model>,
        db: &sea_orm::DatabaseConnection,
    ) -> Result<Vec<adm_menu::Model>, SvcError> {
        if menus.is_empty() {
            return Ok(menus);
        }
        let hidden: std::collections::HashSet<(i64, String)> = adm_menu::Entity::find()
            .filter(
                sea_orm::Condition::any()
                    .add(adm_menu::Column::Enabled.eq(false))
                    .add(adm_menu::Column::Visible.eq(false)),
            )
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?
            .into_iter()
            .map(|menu| (menu.app_id, menu.tree_code))
            .collect();
        Ok(menus
            .into_iter()
            .filter(|menu| !hidden_ancestor(&hidden, menu.app_id, &menu.tree_code))
            .collect())
    }

    async fn load_perms(
        role_ids: &[i64],
        db: &sea_orm::DatabaseConnection,
    ) -> Result<Vec<adm_perm::Model>, SvcError> {
        if role_ids.is_empty() {
            return Ok(Vec::new());
        }
        let perm_ids: Vec<i64> = adm_role_perm::Entity::find()
            .filter(adm_role_perm::Column::RoleId.is_in(role_ids.to_vec()))
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?
            .into_iter()
            .map(|link| link.perm_id)
            .collect();
        if perm_ids.is_empty() {
            return Ok(Vec::new());
        }
        adm_perm::Entity::find()
            .filter(adm_perm::Column::Id.is_in(perm_ids))
            .filter(adm_perm::Column::Enabled.eq(true))
            .order_by_asc(adm_perm::Column::SortOrder)
            .order_by_asc(adm_perm::Column::Id)
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)
            .map_err(Into::into)
    }

    /// # 当前用户的角色可见范围
    ///
    /// 三条轴分别查三张表，再合成一个带 `scopeType` 的列表下发。
    /// 白名单语义：某张表没有行，说明该维度没有限制（全量可见）。
    async fn load_scopes(
        role_ids: &[i64],
        roles: &[adm_role::Model],
        db: &sea_orm::DatabaseConnection,
    ) -> Result<Vec<AdmRoleScopeVo>, SvcError> {
        if role_ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids = role_ids.to_vec();
        let role_names: HashMap<i64, String> = roles
            .iter()
            .map(|role| (role.id, role.name.clone()))
            .collect();

        let realm_rows = adm_role_realm_scope::Entity::find()
            .filter(adm_role_realm_scope::Column::RoleId.is_in(ids.clone()))
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?;
        let org_rows = adm_role_org_scope::Entity::find()
            .filter(adm_role_org_scope::Column::RoleId.is_in(ids.clone()))
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?;
        let app_rows = adm_role_app_scope::Entity::find()
            .filter(adm_role_app_scope::Column::RoleId.is_in(ids))
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?;

        let mut result = Vec::with_capacity(realm_rows.len() + org_rows.len() + app_rows.len());
        for row in realm_rows {
            result.push(AdmRoleScopeVo {
                id: row.id as u64,
                role_id: row.role_id as u64,
                role_name: role_names.get(&row.role_id).cloned(),
                realm_id: Some(row.realm_id.to_string()),
                org_id: None,
                app_id: None,
                scope_type: "realm".to_string(),
            });
        }
        for row in org_rows {
            result.push(AdmRoleScopeVo {
                id: row.id as u64,
                role_id: row.role_id as u64,
                role_name: role_names.get(&row.role_id).cloned(),
                realm_id: None,
                org_id: Some(row.org_id.to_string()),
                app_id: None,
                scope_type: "org".to_string(),
            });
        }
        for row in app_rows {
            result.push(AdmRoleScopeVo {
                id: row.id as u64,
                role_id: row.role_id as u64,
                role_name: role_names.get(&row.role_id).cloned(),
                realm_id: None,
                org_id: None,
                app_id: Some(row.app_id.to_string()),
                scope_type: "app".to_string(),
            });
        }
        result.sort_by(|left, right| {
            left.role_id
                .cmp(&right.role_id)
                .then_with(|| left.scope_type.cmp(&right.scope_type))
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok(result)
    }

    /// # 当前用户生效的首页配置
    ///
    /// 按角色 `sort_order` 取第一份「启用且有启用 widget」的角色配置；
    /// 角色都没有时回落全局模板。返回前按 `permUrn` 前缀过滤并去掉停用项。
    pub async fn effective_dashboard(
        ctx: &AdmDashboardUserContext,
    ) -> Result<Option<AdmDashboardVo>, SvcError> {
        let db = get_db_conn()?;

        if !ctx.roles.is_empty() {
            let role_ids: Vec<i64> = ctx.roles.iter().map(|role| role.id).collect();
            let dashboards = adm_dashboard::Entity::find()
                .filter(adm_dashboard::Column::RoleId.is_in(role_ids))
                .filter(adm_dashboard::Column::Enabled.eq(true))
                .all(db.as_ref())
                .await
                .map_err(DaoError::parse_db_err)?;
            let by_role: HashMap<i64, adm_dashboard::Model> = dashboards
                .into_iter()
                .filter_map(|dash| dash.role_id.map(|role_id| (role_id, dash)))
                .collect();

            for role in &ctx.roles {
                let Some(dash) = by_role.get(&role.id) else {
                    continue;
                };
                let widgets =
                    Self::load_widgets(&dash.id, true, Some(&ctx.perm_urns), db.as_ref()).await?;
                if widgets.is_empty() {
                    continue;
                }
                return Ok(Some(Self::dashboard_vo(
                    dash,
                    Some(role.name.clone()),
                    widgets,
                    "role",
                )));
            }
        }

        let global = adm_dashboard::Entity::find()
            .filter(adm_dashboard::Column::RoleId.is_null())
            .filter(adm_dashboard::Column::Enabled.eq(true))
            .one(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let Some(global) = global else {
            return Ok(None);
        };
        let widgets =
            Self::load_widgets(&global.id, true, Some(&ctx.perm_urns), db.as_ref()).await?;
        if widgets.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self::dashboard_vo(&global, None, widgets, "global")))
    }

    /// # 按用户 ID 读取生效配置（`GET /adm/dashboard/effective`）
    pub async fn effective_config(user_id: u64) -> Result<Option<AdmDashboardVo>, SvcError> {
        let ctx = Self::load_user_context(user_id).await?;
        Self::effective_dashboard(&ctx).await
    }

    async fn load_widgets(
        dashboard_id: &i64,
        enabled_only: bool,
        perm_urns: Option<&[String]>,
        db: &sea_orm::DatabaseConnection,
    ) -> Result<Vec<AdmDashboardWidgetVo>, SvcError> {
        let mut query = adm_dashboard_widget::Entity::find()
            .filter(adm_dashboard_widget::Column::DashboardId.eq(*dashboard_id));
        if enabled_only {
            query = query.filter(adm_dashboard_widget::Column::Enabled.eq(true));
        }
        let rows = query
            .order_by_asc(adm_dashboard_widget::Column::SortOrder)
            .order_by_asc(adm_dashboard_widget::Column::Id)
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?;

        let mut widgets = Vec::with_capacity(rows.len());
        for row in rows {
            if let Some(perms) = perm_urns
                && !Self::permitted(perms, row.perm_urn.as_deref())
            {
                continue;
            }
            widgets.push(Self::widget_vo(row));
        }
        Ok(widgets)
    }

    fn widget_vo(row: adm_dashboard_widget::Model) -> AdmDashboardWidgetVo {
        let params = row
            .params
            .as_deref()
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .filter(Value::is_object)
            .or_else(|| Some(json!({})));
        AdmDashboardWidgetVo {
            id: row.id as u64,
            dashboard_id: row.dashboard_id as u64,
            widget_type: row.widget_type,
            title: row.title,
            service: row.service,
            endpoint: row.endpoint,
            params,
            perm_urn: row.perm_urn,
            scope_aware: row.scope_aware,
            sort_order: row.sort_order,
            enabled: row.enabled,
        }
    }

    fn dashboard_vo(
        dash: &adm_dashboard::Model,
        role_name: Option<String>,
        widgets: Vec<AdmDashboardWidgetVo>,
        source: &str,
    ) -> AdmDashboardVo {
        AdmDashboardVo {
            id: dash.id as u64,
            role_id: dash.role_id.map(|id| id.to_string()),
            role_name,
            name: dash.name.clone(),
            remark: dash.remark.clone(),
            enabled: dash.enabled,
            source: source.to_string(),
            scope_aware: widgets.iter().any(|widget| widget.scope_aware),
            widgets,
        }
    }

    /// 权限 URN 前缀匹配，与前端 `matchPermUrn` 的规则一致
    ///
    /// 必须落在路径段边界上：只做 `starts_with` 会让 `GET:/adm/role` 误命中
    /// `GET:/adm/role-group`、`GET:/adm/role-user` 等相邻实体。
    fn permitted(perm_urns: &[String], required: Option<&str>) -> bool {
        let Some(required) = required.map(str::trim).filter(|text| !text.is_empty()) else {
            return true;
        };
        let prefix = required.trim_end_matches('/').to_lowercase();
        if prefix.is_empty() {
            return false;
        }
        let nested = format!("{prefix}/");
        perm_urns.iter().any(|urn| {
            let value = urn.trim().to_lowercase();
            value == prefix || value.starts_with(&nested)
        })
    }

    /// # 管理页：列出全部配置
    pub async fn list_configs() -> Result<Vec<AdmDashboardVo>, SvcError> {
        let db = get_db_conn()?;
        let dashboards = adm_dashboard::Entity::find()
            .order_by_asc(adm_dashboard::Column::Id)
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let roles = adm_role::Entity::find()
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let role_map: HashMap<i64, adm_role::Model> =
            roles.into_iter().map(|role| (role.id, role)).collect();

        let mut result = Vec::with_capacity(dashboards.len());
        for dash in dashboards {
            let widgets = Self::load_widgets(&dash.id, false, None, db.as_ref()).await?;
            let role_name = dash
                .role_id
                .and_then(|role_id| role_map.get(&role_id).map(|role| role.name.clone()));
            let source = if dash.role_id.is_some() {
                "role"
            } else {
                "global"
            };
            result.push(Self::dashboard_vo(&dash, role_name, widgets, source));
        }

        // 全局模板排最前，其余按角色 sortOrder / id 排
        result.sort_by(|left, right| {
            let left_key = left
                .role_id
                .as_deref()
                .and_then(|id| id.parse::<i64>().ok())
                .and_then(|id| role_map.get(&id).map(|role| (role.sort_order, id)))
                .unwrap_or((i32::MIN, 0));
            let right_key = right
                .role_id
                .as_deref()
                .and_then(|id| id.parse::<i64>().ok())
                .and_then(|id| role_map.get(&id).map(|role| (role.sort_order, id)))
                .unwrap_or((i32::MIN, 0));
            left_key
                .0
                .cmp(&right_key.0)
                .then(left_key.1.cmp(&right_key.1))
        });
        Ok(result)
    }

    /// # 管理页：读取单份配置
    pub async fn get_config(role_id: Option<i64>) -> Result<Option<AdmDashboardVo>, SvcError> {
        let db = get_db_conn()?;
        let dash = Self::find_dashboard(role_id, db.as_ref()).await?;
        let Some(dash) = dash else {
            return Ok(None);
        };
        let widgets = Self::load_widgets(&dash.id, false, None, db.as_ref()).await?;
        let role_name = match dash.role_id {
            Some(role_id) => adm_role::Entity::find_by_id(role_id)
                .one(db.as_ref())
                .await
                .map_err(DaoError::parse_db_err)?
                .map(|role| role.name),
            None => None,
        };
        let source = if dash.role_id.is_some() {
            "role"
        } else {
            "global"
        };
        Ok(Some(Self::dashboard_vo(&dash, role_name, widgets, source)))
    }

    async fn find_dashboard<C>(
        role_id: Option<i64>,
        db: &C,
    ) -> Result<Option<adm_dashboard::Model>, SvcError>
    where
        C: ConnectionTrait,
    {
        let mut query = adm_dashboard::Entity::find();
        query = match role_id {
            Some(role_id) => query.filter(adm_dashboard::Column::RoleId.eq(role_id)),
            None => query.filter(adm_dashboard::Column::RoleId.is_null()),
        };
        query
            .one(db)
            .await
            .map_err(DaoError::parse_db_err)
            .map_err(Into::into)
    }

    /// # 保存（整份替换）
    ///
    /// 校验点：
    /// - 角色必须存在；全局模板 `roleId` 为空
    /// - widget 类型必须在 `adm_widget_type` 且启用
    /// - `service + endpoint` 必须在 `adm_widget_endpoint` 目录且启用
    ///   （只存逻辑键，禁止任意 URL / 端点，天然防 SSRF）
    /// - 排序由服务端按 `(index + 1) * 10` 重算
    pub async fn save_config(
        dto: AdmDashboardSaveDto,
        operator_id: u64,
    ) -> Result<AdmDashboardVo, SvcError> {
        let role_id = parse_optional_id(dto.role_id.as_deref(), "roleId")?;
        if dto.widgets.len() > MAX_WIDGETS {
            return Err(invalid(format!("widget 数量不能超过 {MAX_WIDGETS}")));
        }

        let db = get_db_conn()?;
        let role = match role_id {
            Some(role_id) => Some(
                adm_role::Entity::find_by_id(role_id)
                    .one(db.as_ref())
                    .await
                    .map_err(DaoError::parse_db_err)?
                    .ok_or_else(|| SvcError::NotFound(format!("角色 {role_id} 不存在")))?,
            ),
            None => None,
        };
        let widget_types: HashMap<String, adm_widget_type::Model> = adm_widget_type::Entity::find()
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?
            .into_iter()
            .map(|row| (row.code.clone(), row))
            .collect();
        let allowed_endpoints: HashSet<(String, String)> = adm_widget_endpoint::Entity::find()
            .filter(adm_widget_endpoint::Column::Enabled.eq(true))
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?
            .into_iter()
            .map(|row| (row.service, row.endpoint))
            .collect();

        let now = now_ms() as i64;
        let mut specs = Vec::with_capacity(dto.widgets.len());
        for (index, item) in dto.widgets.iter().enumerate() {
            let typed = widget_types
                .get(&item.widget_type)
                .ok_or_else(|| invalid(format!("未注册的 widget 类型 `{}`", item.widget_type)))?;
            if !typed.enabled {
                return Err(invalid(format!(
                    "widget 类型 `{}` 已停用",
                    item.widget_type
                )));
            }

            let service = item
                .service
                .clone()
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| typed.default_service.clone());
            let endpoint = item
                .endpoint
                .clone()
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| typed.default_endpoint.clone());
            if !allowed_endpoints.contains(&(service.clone(), endpoint.clone())) {
                return Err(invalid(format!(
                    "端点 `{service}/{endpoint}` 不在已启用的 widget 端点目录"
                )));
            }

            let params = match item.params.clone() {
                Some(Value::Object(object)) => Value::Object(object),
                Some(Value::Null) | None => typed
                    .default_params
                    .as_deref()
                    .and_then(|text| serde_json::from_str::<Value>(text).ok())
                    .filter(Value::is_object)
                    .unwrap_or_else(|| json!({})),
                Some(_) => return Err(invalid("params 必须是 JSON 对象".to_string())),
            };

            let title = item
                .title
                .clone()
                .map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty())
                .unwrap_or_else(|| typed.name.clone());
            if title.chars().count() > 64 {
                return Err(invalid("widget 标题不能超过 64 个字符".to_string()));
            }
            let perm_urn = item
                .perm_urn
                .clone()
                .map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty());
            if perm_urn.as_deref().map(str::len).unwrap_or(0) > 128 {
                return Err(invalid("权限 URN 不能超过 128 个字符".to_string()));
            }

            specs.push(WidgetSpec {
                widget_type: item.widget_type.clone(),
                title,
                service,
                endpoint,
                params,
                perm_urn,
                scope_aware: item.scope_aware.unwrap_or(typed.default_scope_aware),
                sort_order: (index as i32 + 1) * 10,
                enabled: item.enabled.unwrap_or(true),
            });
        }

        let name = dto
            .name
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| match &role {
                Some(role) => format!("{}首页", role.name),
                None => "全局兜底首页".to_string(),
            });
        if name.chars().count() > 64 {
            return Err(invalid("配置名不能超过 64 个字符".to_string()));
        }
        let remark = dto
            .remark
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string);
        if remark.as_deref().map(str::len).unwrap_or(0) > 255 {
            return Err(invalid("备注不能超过 255 个字符".to_string()));
        }

        let tx = begin_transaction(db.as_ref()).await?;
        let existing = Self::find_dashboard(role_id, &tx).await?;
        let dashboard_id = match existing {
            Some(model) => {
                let id = model.id;
                let mut active: adm_dashboard::ActiveModel = model.into();
                active.name = Set(name);
                active.remark = Set(remark);
                active.enabled = Set(dto.enabled.unwrap_or(true));
                active.updater_id = Set(operator_id as i64);
                active.update_ms = Set(now);
                active.update(&tx).await.map_err(DaoError::parse_db_err)?;
                id
            }
            None => {
                let id = idworker::next_id()? as i64;
                let active = adm_dashboard::ActiveModel {
                    id: Set(id),
                    role_id: Set(role_id),
                    name: Set(name),
                    remark: Set(remark),
                    enabled: Set(dto.enabled.unwrap_or(true)),
                    creater_id: Set(operator_id as i64),
                    create_ms: Set(now),
                    updater_id: Set(operator_id as i64),
                    update_ms: Set(now),
                };
                adm_dashboard::Entity::insert(active)
                    .exec(&tx)
                    .await
                    .map_err(DaoError::parse_db_err)?;
                id
            }
        };

        adm_dashboard_widget::Entity::delete_many()
            .filter(adm_dashboard_widget::Column::DashboardId.eq(dashboard_id))
            .exec(&tx)
            .await
            .map_err(DaoError::parse_db_err)?;

        for spec in &specs {
            let widget_id = idworker::next_id()? as i64;
            let active = adm_dashboard_widget::ActiveModel {
                id: Set(widget_id),
                dashboard_id: Set(dashboard_id),
                widget_type: Set(spec.widget_type.clone()),
                title: Set(spec.title.clone()),
                service: Set(spec.service.clone()),
                endpoint: Set(spec.endpoint.clone()),
                params: Set(Some(
                    serde_json::to_string(&spec.params).unwrap_or_else(|_| "{}".to_string()),
                )),
                perm_urn: Set(spec.perm_urn.clone()),
                scope_aware: Set(spec.scope_aware),
                sort_order: Set(spec.sort_order),
                enabled: Set(spec.enabled),
                creater_id: Set(operator_id as i64),
                create_ms: Set(now),
                updater_id: Set(operator_id as i64),
                update_ms: Set(now),
            };
            adm_dashboard_widget::Entity::insert(active)
                .exec(&tx)
                .await
                .map_err(DaoError::parse_db_err)?;
        }

        commit_transaction(tx).await?;
        Self::get_config(role_id)
            .await?
            .ok_or_else(|| SvcError::NotFound("保存后未找到首页配置".to_string()))
    }

    /// # 删除角色配置
    ///
    /// 只允许删角色配置；全局兜底模板不允许删除，避免出现「没有任何首页」。
    ///
    /// `adm_dashboard_widget.dashboard_id` 是 RESTRICT 外键，必须先删 widget
    /// 再删配置，且两步在同一事务里，否则删除任何非空配置都会撞外键。
    pub async fn delete_config(role_id: Option<i64>, _operator_id: u64) -> Result<bool, SvcError> {
        let role_id = role_id.ok_or_else(|| invalid("全局兜底配置不允许删除".to_string()))?;
        let db = get_db_conn()?;
        let tx = begin_transaction(db.as_ref()).await?;

        let dashboards = adm_dashboard::Entity::find()
            .filter(adm_dashboard::Column::RoleId.eq(role_id))
            .all(&tx)
            .await
            .map_err(DaoError::parse_db_err)?;
        let mut deleted = 0;
        for dashboard in dashboards {
            adm_dashboard_widget::Entity::delete_many()
                .filter(adm_dashboard_widget::Column::DashboardId.eq(dashboard.id))
                .exec(&tx)
                .await
                .map_err(DaoError::parse_db_err)?;
            deleted += adm_dashboard::Entity::delete_by_id(dashboard.id)
                .exec(&tx)
                .await
                .map_err(DaoError::parse_db_err)?
                .rows_affected;
        }

        commit_transaction(tx).await?;
        Ok(deleted > 0)
    }

    /// # widget 类型目录
    pub async fn widget_types() -> Result<Vec<AdmWidgetTypeVo>, SvcError> {
        let db = get_db_conn()?;
        let rows = adm_widget_type::Entity::find()
            .order_by_asc(adm_widget_type::Column::SortOrder)
            .order_by_asc(adm_widget_type::Column::Id)
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        Ok(rows
            .into_iter()
            .map(|row| AdmWidgetTypeVo {
                id: row.id as u64,
                code: row.code,
                name: row.name,
                default_service: row.default_service,
                default_endpoint: row.default_endpoint,
                description: row.description,
                default_params: row
                    .default_params
                    .as_deref()
                    .and_then(|text| serde_json::from_str::<Value>(text).ok()),
                default_perm_urn: row.default_perm_urn,
                default_scope_aware: row.default_scope_aware,
                sort_order: row.sort_order,
                enabled: row.enabled,
            })
            .collect())
    }

    /// # widget 逻辑端点目录（管理页下拉与保存校验共用）
    ///
    /// 按服务分组返回；包含已停用占位项，管理页只允许选择 `enabled=true`。
    pub async fn endpoints() -> Result<Vec<AdmWidgetServiceVo>, SvcError> {
        let db = get_db_conn()?;
        let rows = adm_widget_endpoint::Entity::find()
            .order_by_asc(adm_widget_endpoint::Column::SortOrder)
            .order_by_asc(adm_widget_endpoint::Column::Id)
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;

        let mut groups: Vec<AdmWidgetServiceVo> = Vec::new();
        for row in rows {
            let index = match groups.iter().position(|group| group.code == row.service) {
                Some(index) => index,
                None => {
                    groups.push(AdmWidgetServiceVo {
                        code: row.service.clone(),
                        name: service_name(&row.service).to_string(),
                        enabled: false,
                        note: None,
                        endpoints: Vec::new(),
                    });
                    groups.len() - 1
                }
            };
            let group = &mut groups[index];
            group.enabled = group.enabled || row.enabled;
            if let Some(note) = &row.note {
                group.note = Some(match group.note.take() {
                    Some(existing) if existing != *note => format!("{existing}；{note}"),
                    Some(existing) => existing,
                    None => note.clone(),
                });
            }
            group.endpoints.push(AdmWidgetEndpointVo {
                key: row.endpoint,
                name: row.name,
                method: row.method,
                params_hint: row.params_hint,
                enabled: row.enabled,
                note: row.note,
            });
        }
        Ok(groups)
    }

    /// 判断某个逻辑端点是否在目录且启用（供 adm 域数据端点自检）
    pub async fn endpoint_enabled(service: &str, endpoint: &str) -> Result<bool, SvcError> {
        let db = get_db_conn()?;
        let row = adm_widget_endpoint::Entity::find()
            .filter(adm_widget_endpoint::Column::Service.eq(service))
            .filter(adm_widget_endpoint::Column::Endpoint.eq(endpoint))
            .one(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        Ok(row.map(|item| item.enabled).unwrap_or(false))
    }
}

/// 保存时的内部规格
#[derive(Debug, Clone)]
struct WidgetSpec {
    widget_type: String,
    title: String,
    service: String,
    endpoint: String,
    params: Value,
    perm_urn: Option<String>,
    scope_aware: bool,
    sort_order: i32,
    enabled: bool,
}

/// 服务展示名；地址由 gatex 按 `/{code}-svr` 解析，这里只做展示。
fn service_name(code: &str) -> &'static str {
    match code {
        "adm" => "adm-svr 账号服务",
        "oss" => "oss-svr 组织服务",
        "msg" => "msg-svr 消息服务",
        "jobx" => "jobx-svr 任务服务",
        _ => "其它服务",
    }
}

fn parse_optional_id(raw: Option<&str>, field: &str) -> Result<Option<i64>, SvcError> {
    match raw.map(str::trim).filter(|text| !text.is_empty()) {
        None => Ok(None),
        Some("global") => Ok(None),
        Some(text) => text
            .parse::<i64>()
            .map(Some)
            .map_err(|_| invalid(format!("{field} 不是合法 ID：{text}"))),
    }
}

fn invalid(message: String) -> SvcError {
    let mut error = validator::ValidationError::new("dashboard_config");
    error.message = Some(std::borrow::Cow::Owned(message));
    SvcError::Validation(error)
}

/// 供 `/me` 直接复用：加载 scopes + 生效配置
pub async fn me_dashboard(
    roles: &[adm_role::Model],
    perm_urns: &[String],
) -> Result<(Vec<AdmRoleScopeVo>, Option<AdmDashboardVo>), SvcError> {
    let ctx = AdmDashboardUserContext {
        user_id: 0,
        user_name: String::new(),
        roles: roles.to_vec(),
        perm_urns: perm_urns.to_vec(),
        menus: Vec::new(),
        scopes: Vec::new(),
    };
    let scopes = {
        let db = get_db_conn()?;
        let role_ids: Vec<i64> = roles.iter().map(|role| role.id).collect();
        AdmDashboardSvc::load_scopes(&role_ids, roles, db.as_ref()).await?
    };
    let dashboard = AdmDashboardSvc::effective_dashboard(&ctx).await?;
    Ok((scopes, dashboard))
}

/// adm 域 widget 端点的统一执行入口。
///
/// 这里没有并行 fan-out、熔断、缓存或 token 转发：adm-svr 只回答自己的
/// 数据；跨服务取数与降级由前端 + gatex 完成。失败也返回 200 + error 信封，
/// 让前端只降级这一张卡片。
pub async fn execute_adm_widget(
    ctx: &AdmDashboardUserContext,
    endpoint: &str,
    params: &Value,
    title: Option<&str>,
) -> AdmWidgetDataVo {
    let started = now_ms();
    let title = title
        .filter(|text| !text.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| endpoint.to_string());
    match super::AdmWidgetDataSvc::exec(endpoint, params, ctx.user_id).await {
        Ok(data) => AdmWidgetDataVo {
            widget_type: widget_type_of(endpoint).to_string(),
            title: title.clone(),
            status: "ok".to_string(),
            data: Some(data),
            error: None,
            generated_ms: now_ms().max(started),
        },
        Err(error) => AdmWidgetDataVo {
            widget_type: widget_type_of(endpoint).to_string(),
            title,
            status: "error".to_string(),
            data: None,
            error: Some(match error {
                SvcError::NotFound(message) => message,
                other => other.to_string(),
            }),
            generated_ms: now_ms().max(started),
        },
    }
}

/// 端点 → 渲染器类型；新增 adm 端点时在这里登记即可。
pub fn widget_type_of(endpoint: &str) -> &'static str {
    match endpoint {
        "stats.count" => "kpi",
        "stats.trend" => "trend",
        "stats.todos" => "todo",
        "logs.recent" => "recent_logs",
        "menu.shortcuts" => "shortcuts",
        "auth.my_permissions" => "my_permissions",
        _ => "unknown",
    }
}

/// `tree_code` 是否存在某个整层祖先命中 `hidden`（每层 3 位；根自身不算祖先）。
fn hidden_ancestor(hidden: &HashSet<(i64, String)>, app_id: i64, tree_code: &str) -> bool {
    if tree_code.len() <= 3 {
        return false;
    }
    (3..tree_code.len())
        .step_by(3)
        .any(|length| hidden.contains(&(app_id, tree_code[..length].to_string())))
}

#[cfg(test)]
mod tests {
    use super::{AdmDashboardSvc, hidden_ancestor};
    use std::collections::HashSet;

    /// 父菜单停用 / 隐藏后子菜单连坐；没授权造成的中间层缺失不算停用
    #[test]
    fn hidden_ancestor_follows_tree_levels() {
        let hidden: HashSet<(i64, String)> = [(1, "001".to_string()), (2, "001001".to_string())]
            .into_iter()
            .collect();
        // 自身停用由查询过滤，这里只看祖先：根节点没有祖先
        assert!(!hidden_ancestor(&hidden, 1, "001"));
        // 001 下的子孙全部命中
        assert!(hidden_ancestor(&hidden, 1, "001001"));
        assert!(hidden_ancestor(&hidden, 1, "001001002"));
        // 别的应用的停用菜单不影响本应用
        assert!(!hidden_ancestor(&hidden, 3, "001001"));
        // 整层对齐：0010 不算 001 的子孙
        assert!(!hidden_ancestor(&hidden, 2, "0010"));
        // 中间层 001 不在 hidden 里（只是没授权），001001 停用时 001001002 才连坐，001002 不受影响
        assert!(hidden_ancestor(&hidden, 2, "001001002"));
        assert!(!hidden_ancestor(&hidden, 2, "001002"));
    }

    fn urns(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    /// 相邻实体不能互相命中：`GET:/adm/role` 不能匹配 `GET:/adm/role-group`
    #[test]
    fn permit_requires_path_segment_boundary() {
        let perms = urns(&["GET:/adm/role-group"]);
        assert!(!AdmDashboardSvc::permitted(&perms, Some("GET:/adm/role")));
        assert!(AdmDashboardSvc::permitted(
            &perms,
            Some("GET:/adm/role-group")
        ));
        assert!(AdmDashboardSvc::permitted(
            &perms,
            Some("get:/adm/role-group/")
        ));
    }

    /// 子路径命中、大小写不敏感；未配置权限要求时一律放行
    #[test]
    fn permit_matches_nested_paths_case_insensitively() {
        let perms = urns(&["GET:/adm/user/page"]);
        assert!(AdmDashboardSvc::permitted(&perms, Some("GET:/adm/user")));
        assert!(!AdmDashboardSvc::permitted(&perms, Some("GET:/adm/person")));
        assert!(AdmDashboardSvc::permitted(&perms, None));
        assert!(AdmDashboardSvc::permitted(&perms, Some("   ")));
    }
}
