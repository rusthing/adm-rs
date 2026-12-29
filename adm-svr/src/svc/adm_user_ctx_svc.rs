//! # 当前用户上下文（/me 菜单与角色可见范围）
//!
//! `/me` 需要的菜单树加载、引用菜单展开与角色可见范围汇总都在这里。
//! 首页已改为各端写死，不再有首页配置服务与 widget 数据服务。

use crate::mo::{
    adm_app, adm_menu, adm_role, adm_role_app_scope, adm_role_menu, adm_role_org_scope,
    adm_role_realm_scope,
};
use crate::vo::{AdmNavMenuVo, AdmRoleScopeVo};
use robotech::dao::DaoError;
use robotech::db::get_db_conn;
use robotech::svc::SvcError;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder};
use std::collections::{HashMap, HashSet};

use super::adm_menu_ref_svc::APP_KIND_STANDALONE;


/// # 导航菜单行
///
/// `adm_menu` 的一行 + 引用行解析出来的来源应用信息。来源应用只在这里查一次。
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

/// # 当前用户上下文服务
pub struct AdmUserCtxSvc;

impl AdmUserCtxSvc {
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

        // 应用可见范围与角色菜单取交集：显式 app_scope 优先；未配置的角色按
        // 已授权菜单所属应用推导。启用状态由统一解析函数过滤。
        let visible_app_ids = super::resolve_visible_app_ids(role_ids, db).await?;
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
        // 菜单应用的旧手工行已不参与可见性计算，不能继续在范围摘要里显示为有效限制。
        let apps_with_menus: std::collections::HashSet<i64> = adm_menu::Entity::find()
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?
            .into_iter()
            .map(|menu| menu.app_id)
            .collect();
        let app_rows: Vec<_> = app_rows
            .into_iter()
            .filter(|row| !apps_with_menus.contains(&row.app_id))
            .collect();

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

    /// # 当前用户的角色可见范围（`/me` 直接复用）
    pub async fn load_user_scopes(
        roles: &[adm_role::Model],
    ) -> Result<Vec<AdmRoleScopeVo>, SvcError> {
        let db = get_db_conn()?;
        let role_ids: Vec<i64> = roles.iter().map(|role| role.id).collect();
        Self::load_scopes(&role_ids, roles, db.as_ref()).await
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
    use super::hidden_ancestor;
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
}
