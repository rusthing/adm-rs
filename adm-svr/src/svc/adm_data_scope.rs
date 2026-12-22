//! # 角色可见范围：请求上下文与强制过滤策略
//!
//! 三张表各自是一条独立的轴，都是**可见范围白名单**，不管功能权限：
//!
//! | 表 | 管什么 |
//! |---|---|
//! | `adm_role_realm_scope` | 能看哪些领域（进而看这些领域里的用户/组织） |
//! | `adm_role_org_scope`   | 能看哪些组织（含子孙组织） |
//! | `adm_role_app_scope`   | 无菜单应用能进哪些；菜单应用由角色菜单授权推导 |
//!
//! ## 角色绑定的组织范围
//!
//! `adm_role_user.org_id` 把「用户 × 角色」这条绑定本身收窄到某个组织（含子树）：
//!
//! - 为空 = 全局绑定，沿用角色级三条轴；
//! - 非空 = 该绑定只在该组织子树内生效，优先于角色的 `adm_role_org_scope`；
//! - 多个绑定取并集；只要有一个全局绑定，组织轴就按全局口径计算（仍受角色级范围约束）。
//!
//! 只有组织级绑定（没有任何全局绑定）的用户属于「组织内管理员」：只能使用组织数据类
//! 权限点（[`ORG_SCOPED_PERM_SUBJECTS`]），角色 / 权限 / 菜单 / 应用等全局配置接口
//! 一律拒绝——否则拿着系统管理员角色就能给自己加全局绑定或改角色权限，范围形同虚设。
//!
//! ## 白名单语义
//!
//! - 领域、组织轴：角色在该轴没有行 ⇒ 不限制；配了行 ⇒ 只看配置范围。
//! - 应用轴：有菜单的应用由各角色已授权菜单推导；全局没有菜单的应用才读取
//!   `adm_role_app_scope` 手动白名单。旧的菜单应用范围行不参与计算。
//! - 多个角色取并集；当前用户自己始终可见，避免受限管理员把自己过滤掉。
//!
//! ## 生效路径
//!
//! [`with_scope`] 由 `require_auth` 中间件把一次请求的上下文包进 `task_local`，
//! 之后 [`AdmDataScope::condition`] 被 `robotech::dao` 的 `#[dao]` 宏在大多数
//! 读写查询里同步调用——因此列表、单条读、改、删、KPI 统计都被同一套条件覆盖。
//! `adm_app` / `adm_menu` 的后台配置 CRUD 是例外：桌面应用范围只过滤桌面目录和
//! `/me` 菜单，不能限制角色授权时可选的应用与菜单。
//! 没有上下文的后台任务（启动装配、登录链路）一律视为不受限。

use crate::mo::{
    adm_app, adm_menu, adm_org, adm_org_user, adm_org_user_role, adm_person, adm_realm,
    adm_realm_org, adm_realm_user, adm_role, adm_role_app_scope, adm_role_menu,
    adm_role_org_scope, adm_role_realm_scope, adm_role_user, adm_user,
};
use robotech::dao::{DaoError, DataScope};
use robotech::db::get_db_conn;
use robotech::svc::SvcError;
use sea_orm::{ColumnTrait, Condition, ConnectionTrait, EntityTrait, QueryFilter};
use std::collections::HashSet;
use std::future::Future;

/// 仅持有组织级角色绑定的用户可以使用的权限主体。
///
/// 这些主体的数据表受组织范围过滤（`adm_org` / `adm_user` / `adm_person` /
/// `adm_org_user` / `adm_org_user_role`），其余主体（角色、权限、菜单、应用、
/// 领域、系统配置、日志……）属于全局配置，只允许全局绑定访问。
pub const ORG_SCOPED_PERM_SUBJECTS: &[&str] = &["组织", "人员", "用户", "组织成员", "组织岗位"];

/// 权限主体是否允许组织级绑定使用。
pub fn subject_allowed_for_org_scoped(subject: &str) -> bool {
    ORG_SCOPED_PERM_SUBJECTS.contains(&subject)
}

tokio::task_local! {
    /// 请求级数据范围上下文；未设置时视为不受限（后台任务 / 登录链路）
    static REQUEST_SCOPE: AdmScopeCtx;
}

/// 各维度的可见 ID 集合。`None` = 该维度没有限制（全量可见）。
#[derive(Debug, Clone, Default)]
pub struct AdmScopeSets {
    /// 可见领域；`Some` 时 `adm_realm` 受限
    pub realm_ids: Option<Vec<i64>>,
    /// 可见组织（已展开子树）；`Some` 时 `adm_org` / `adm_org_user` 受限
    pub org_ids: Option<Vec<i64>>,
    /// 可见用户；`Some` 时 `adm_user` 受限
    pub user_ids: Option<Vec<i64>>,
    /// 可见人员；`Some` 时 `adm_person` 受限
    pub person_ids: Option<Vec<i64>>,
    /// 桌面可见应用；`Some` 时桌面目录与 `/me` 菜单受限，后台配置 CRUD 不受限
    pub app_ids: Option<Vec<i64>>,
}

/// 一次请求的完整上下文
#[derive(Debug, Clone)]
pub struct AdmScopeCtx {
    pub user_id: u64,
    /// 启用中的角色；没有角色时为空。接口级授权按它查权限绑定
    pub role_ids: Vec<i64>,
    /// 是否只有组织级角色绑定（没有任何启用的全局绑定）。
    /// `true` 时只能使用组织数据类权限点，全局配置接口一律拒绝。
    pub org_scoped_only: bool,
    pub sets: AdmScopeSets,
}

/// # 读取当前请求的上下文
///
/// 没有上下文（启动装配、登录、token 校验链路）时返回 `None`，即不限制。
pub fn current_scope() -> Option<AdmScopeCtx> {
    REQUEST_SCOPE.try_with(|ctx| ctx.clone()).ok()
}

/// # 在指定上下文内执行 future
///
/// 由 `require_auth` 中间件调用，作用域覆盖整个下游 handler。
pub async fn with_scope<F>(ctx: AdmScopeCtx, future: F) -> F::Output
where
    F: Future,
{
    REQUEST_SCOPE.scope(ctx, future).await
}

/// # 计算某个用户的可见范围
///
/// 只在中间件里算一次，后续所有 DAO 查询直接读缓存的 ID 集合，
/// 不会每条 SQL 都回查三张 scope 表。
pub async fn load_scope_ctx(user_id: u64) -> Result<AdmScopeCtx, SvcError> {
    let db = get_db_conn()?;
    let conn = db.as_ref();

    let links: Vec<adm_role_user::Model> = adm_role_user::Entity::find()
        .filter(adm_role_user::Column::UserId.eq(user_id as i64))
        .all(conn)
        .await
        .map_err(DaoError::parse_db_err)?;
    if links.is_empty() {
        return Ok(AdmScopeCtx {
            user_id,
            role_ids: Vec::new(),
            org_scoped_only: false,
            sets: AdmScopeSets {
                app_ids: Some(vec![-1]),
                ..Default::default()
            },
        });
    }

    let mut role_ids: Vec<i64> = links.iter().map(|link| link.role_id).collect();
    role_ids.sort_unstable();
    role_ids.dedup();

    // 停用角色的授权不生效
    let active_role_ids: Vec<i64> = adm_role::Entity::find()
        .filter(adm_role::Column::Id.is_in(role_ids))
        .filter(adm_role::Column::Enabled.eq(true))
        .all(conn)
        .await
        .map_err(DaoError::parse_db_err)?
        .into_iter()
        .map(|role| role.id)
        .collect();
    if active_role_ids.is_empty() {
        return Ok(AdmScopeCtx {
            user_id,
            role_ids: active_role_ids,
            org_scoped_only: false,
            sets: AdmScopeSets {
                app_ids: Some(vec![-1]),
                ..Default::default()
            },
        });
    }

    // 只保留启用角色上的绑定：停用角色的绑定不参与范围计算
    let active_links: Vec<&adm_role_user::Model> = links
        .iter()
        .filter(|link| active_role_ids.contains(&link.role_id))
        .collect();
    let has_global_binding = active_links.iter().any(|link| link.org_id.is_none());
    let org_scoped_only = !active_links.is_empty() && !has_global_binding;

    let realm_ids: Vec<i64> = adm_role_realm_scope::Entity::find()
        .filter(adm_role_realm_scope::Column::RoleId.is_in(active_role_ids.clone()))
        .all(conn)
        .await
        .map_err(DaoError::parse_db_err)?
        .into_iter()
        .map(|row| row.realm_id)
        .collect();
    let role_org_rows: Vec<adm_role_org_scope::Model> = adm_role_org_scope::Entity::find()
        .filter(adm_role_org_scope::Column::RoleId.is_in(active_role_ids.clone()))
        .all(conn)
        .await
        .map_err(DaoError::parse_db_err)?;

    // 组织轴：按绑定聚合（见 `resolve_binding_org_roots` 的注释）
    let (org_roots, org_unrestricted) = resolve_binding_org_roots(&active_links, &role_org_rows);
    let app_ids = resolve_visible_app_ids(&active_role_ids, conn).await?;

    let mut sets = AdmScopeSets {
        realm_ids: non_empty(realm_ids.clone()),
        // Some(空集合的哨兵) 表示没有任何可见应用，不能退化成不过滤。
        app_ids: Some(empty_matches_nothing(app_ids)),
        ..Default::default()
    };
    // 一条范围都没配 ⇒ 全量可见，后面的查询都不必再打
    if realm_ids.is_empty() && org_roots.is_empty() && org_unrestricted {
        return Ok(AdmScopeCtx {
            user_id,
            role_ids: active_role_ids,
            org_scoped_only,
            sets,
        });
    }

    // 领域轴 → 用户 / 组织
    let mut org_ids: HashSet<i64> = HashSet::new();
    let mut user_ids: HashSet<i64> = HashSet::new();
    if !realm_ids.is_empty() {
        let realm_users = adm_realm_user::Entity::find()
            .filter(adm_realm_user::Column::RealmId.is_in(realm_ids.clone()))
            .all(conn)
            .await
            .map_err(DaoError::parse_db_err)?;
        for row in realm_users {
            user_ids.insert(row.user_id);
        }
        let realm_orgs = adm_realm_org::Entity::find()
            .filter(adm_realm_org::Column::RealmId.is_in(realm_ids.clone()))
            .all(conn)
            .await
            .map_err(DaoError::parse_db_err)?;
        for row in realm_orgs {
            org_ids.insert(row.org_id);
        }
    }

    // 组织轴 → 展开子树（tree_code 每 3 位一层）
    if !org_roots.is_empty() {
        let all_orgs = adm_org::Entity::find()
            .all(conn)
            .await
            .map_err(DaoError::parse_db_err)?;
        let prefixes: Vec<String> = all_orgs
            .iter()
            .filter(|org| org_roots.contains(&org.id))
            .map(|org| org.tree_code.clone())
            .collect();
        for org in &all_orgs {
            if prefixes
                .iter()
                .any(|prefix| is_in_subtree(&org.tree_code, prefix))
            {
                org_ids.insert(org.id);
            }
        }
    }

    // 组织范围里的用户
    if !org_ids.is_empty() {
        let org_id_list: Vec<i64> = org_ids.iter().copied().collect();
        let org_users = adm_org_user::Entity::find()
            .filter(adm_org_user::Column::OrgId.is_in(org_id_list.clone()))
            .all(conn)
            .await
            .map_err(DaoError::parse_db_err)?;
        for row in org_users {
            user_ids.insert(row.user_id);
        }
        sets.org_ids = non_empty(org_id_list);
    } else {
        // 配了范围但没有命中任何组织（含"只配了领域但该领域下无组织"）：
        // 不能退化成全量，否则组织列表会把范围外数据漏出来
        sets.org_ids = Some(vec![-1]);
    }

    // 当前用户自己始终可见
    user_ids.insert(user_id as i64);
    let visible_users: Vec<i64> = user_ids.into_iter().collect();
    sets.user_ids = non_empty(visible_users.clone());

    // 人员随用户：person_id ← adm_user
    let person_ids: Vec<i64> = adm_user::Entity::find()
        .filter(adm_user::Column::Id.is_in(visible_users))
        .all(conn)
        .await
        .map_err(DaoError::parse_db_err)?
        .into_iter()
        .filter_map(|user| user.person_id)
        .collect();
    sets.person_ids = Some(empty_matches_nothing(person_ids));

    Ok(AdmScopeCtx {
        user_id,
        role_ids: active_role_ids,
        org_scoped_only,
        sets,
    })
}

/// # 按角色绑定聚合组织根
///
/// * 组织级绑定 → 该组织子树，优先于角色的 `adm_role_org_scope`；
/// * 全局绑定 → 角色的 `adm_role_org_scope`，没配行则组织轴不受限。
///
/// 多个绑定取并集；只要有一条全局绑定且其角色没配组织范围，整体就不受限。
/// 返回 `(组织根, 是否不受限)`，由调用方展开子树并叠加领域轴。
fn resolve_binding_org_roots(
    links: &[&adm_role_user::Model],
    role_org_rows: &[adm_role_org_scope::Model],
) -> (Vec<i64>, bool) {
    let mut roots = Vec::new();
    let mut unrestricted = false;
    for link in links {
        if let Some(org_id) = link.org_id {
            roots.push(org_id);
            continue;
        }
        let mut has_role_scope = false;
        for row in role_org_rows
            .iter()
            .filter(|row| row.role_id == link.role_id)
        {
            roots.push(row.org_id);
            has_role_scope = true;
        }
        if !has_role_scope {
            unrestricted = true;
        }
    }
    (roots, unrestricted)
}

/// 合并两类来源并排序：菜单应用只认菜单推导，手工范围只认无菜单应用。
fn collect_visible_app_ids(
    enabled_app_ids: &HashSet<i64>,
    apps_with_menus: &HashSet<i64>,
    manual_app_ids: impl IntoIterator<Item = i64>,
    inherited_menu_app_ids: impl IntoIterator<Item = i64>,
) -> Vec<i64> {
    let mut app_ids: HashSet<i64> = inherited_menu_app_ids
        .into_iter()
        .chain(
            manual_app_ids
                .into_iter()
                .filter(|app_id| !apps_with_menus.contains(app_id)),
        )
        .filter(|app_id| enabled_app_ids.contains(app_id))
        .collect();
    let mut out: Vec<i64> = app_ids.drain().collect();
    out.sort_unstable();
    out
}

/// 计算一组启用角色可见的应用 ID（去重）。
///
/// 应用轴与领域/组织轴不同，**没有“整轴未配置就全量”的兜底**：
/// - 只要应用在 `adm_menu` 中有菜单，就从这些角色已授权的启用、可见菜单推导；
///   `adm_role_app_scope` 中同一应用的旧手工行不能覆盖菜单授权；
/// - 全局没有任何菜单的应用（生活、设置、关于等）才读取手工应用范围；
/// - 多角色取并集；
/// - 无角色、无绑定、无有效菜单且未手工授权时返回空集合。
///
/// 启用状态在这里统一与 `adm_app.enabled` 取交集，目录和 `/me` 菜单共用本函数。
pub async fn resolve_visible_app_ids<C: ConnectionTrait>(
    role_ids: &[i64],
    db: &C,
) -> Result<Vec<i64>, SvcError> {
    if role_ids.is_empty() {
        return Ok(Vec::new());
    }
    let role_ids = role_ids.to_vec();
    let enabled_app_ids: HashSet<i64> = adm_app::Entity::find()
        .filter(adm_app::Column::Enabled.eq(true))
        .all(db)
        .await
        .map_err(DaoError::parse_db_err)?
        .into_iter()
        .map(|app| app.id)
        .collect();

    let menu_app_ids: HashSet<i64> = adm_menu::Entity::find()
        .all(db)
        .await
        .map_err(DaoError::parse_db_err)?
        .into_iter()
        .map(|menu| menu.app_id)
        .collect();

    let scopes = adm_role_app_scope::Entity::find()
        .filter(adm_role_app_scope::Column::RoleId.is_in(role_ids.clone()))
        .all(db)
        .await
        .map_err(DaoError::parse_db_err)?;
    let manual_app_ids = scopes.into_iter().map(|row| row.app_id);

    let menu_ids: Vec<i64> = adm_role_menu::Entity::find()
        .filter(adm_role_menu::Column::RoleId.is_in(role_ids))
        .all(db)
        .await
        .map_err(DaoError::parse_db_err)?
        .into_iter()
        .map(|row| row.menu_id)
        .collect();
    let mut inherited_menu_app_ids = Vec::new();
    if !menu_ids.is_empty() {
        inherited_menu_app_ids = adm_menu::Entity::find()
            .filter(adm_menu::Column::Id.is_in(menu_ids))
            .filter(adm_menu::Column::Enabled.eq(true))
            .filter(adm_menu::Column::Visible.eq(true))
            .all(db)
            .await
            .map_err(DaoError::parse_db_err)?
            .into_iter()
            .map(|menu| menu.app_id)
            .collect();
    }
    // 即使角色的菜单授权为空，也必须合并手工范围，不能提前 return。
    Ok(collect_visible_app_ids(
        &enabled_app_ids,
        &menu_app_ids,
        manual_app_ids,
        inherited_menu_app_ids,
    ))
}

/// 判断 `code` 是否在以 `prefix` 为根的整棵子树中（含根自身）
fn is_in_subtree(code: &str, prefix: &str) -> bool {
    code.starts_with(prefix) && (code.len() - prefix.len()) % 3 == 0
}

/// 空集合转成"匹配不到任何行"的哨兵，避免 `IN ()` 生成非法 SQL
fn empty_matches_nothing(mut ids: Vec<i64>) -> Vec<i64> {
    if ids.is_empty() {
        ids.push(-1);
    }
    ids
}

fn non_empty(ids: Vec<i64>) -> Option<Vec<i64>> {
    if ids.is_empty() { None } else { Some(ids) }
}

fn only<C>(expr: C) -> Condition
where
    C: Into<Condition>,
{
    Condition::all().add(expr)
}

/// # 业务侧的数据范围策略
///
/// 注册到 `robotech::dao::set_data_scope` 后，`#[dao]` 生成的每个读写方法
/// 都会按表名来问一次条件。这里只做同步的「读缓存 + 拼条件」，不查库。
pub struct AdmDataScope;

impl DataScope for AdmDataScope {
    fn condition(&self, table: &str) -> Option<Condition> {
        let ctx = current_scope()?;
        let sets = &ctx.sets;
        match table {
            "adm_realm" => sets
                .realm_ids
                .as_ref()
                .map(|ids| only(adm_realm::Column::Id.is_in(ids.clone()))),
            // 领域归属表按「可见用户」过滤：org 型 scope 下也必须挡住范围外的用户
            "adm_realm_user" => sets
                .user_ids
                .as_ref()
                .map(|ids| only(adm_realm_user::Column::UserId.is_in(ids.clone()))),
            "adm_realm_org" => sets
                .org_ids
                .as_ref()
                .map(|ids| only(adm_realm_org::Column::OrgId.is_in(ids.clone())))
                .or_else(|| {
                    sets.realm_ids
                        .as_ref()
                        .map(|ids| only(adm_realm_org::Column::RealmId.is_in(ids.clone())))
                }),
            "adm_org" => sets
                .org_ids
                .as_ref()
                .map(|ids| only(adm_org::Column::Id.is_in(ids.clone()))),
            "adm_org_user" => sets
                .org_ids
                .as_ref()
                .map(|ids| only(adm_org_user::Column::OrgId.is_in(ids.clone()))),
            "adm_org_user_role" => sets
                .org_ids
                .as_ref()
                .map(|ids| only(adm_org_user_role::Column::OrgId.is_in(ids.clone()))),
            "adm_user" => sets
                .user_ids
                .as_ref()
                .map(|ids| only(adm_user::Column::Id.is_in(ids.clone()))),
            "adm_person" => sets
                .person_ids
                .as_ref()
                .map(|ids| only(adm_person::Column::Id.is_in(ids.clone()))),
            // `adm_app` / `adm_menu` 的通用 CRUD 是后台功能配置，调用方已经
            // 持有应用/菜单查询或维护权限，不能再按当前管理员自己的桌面范围
            // 收窄，否则只有 adm 可见的管理员无法给其他角色配置应用和菜单。
            // 桌面目录由 `AdmAppSvc::directory` 显式应用 app_ids；
            // `/adm/auth/me` 也只下发当前用户可见应用内的菜单。
            // 其余功能与授权资产（角色、权限、菜单权限、字典、日志……）
            // 与数据范围无关，返回 None 表示不过滤。
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binding_org_scope_overrides_role_scope_and_global_binding_is_unrestricted() {
        let link = |role_id: i64, org_id: Option<i64>| adm_role_user::Model {
            role_id,
            org_id,
            ..Default::default()
        };
        let role_scope = |role_id: i64, org_id: i64| adm_role_org_scope::Model {
            role_id,
            org_id,
            ..Default::default()
        };
        let role_scopes = vec![role_scope(2, 20)];

        // 全局绑定走角色级组织范围
        let global = link(2, None);
        assert_eq!(
            resolve_binding_org_roots(&[&global], &role_scopes),
            (vec![20], false)
        );

        // 组织级绑定优先于角色级范围
        let scoped = link(2, Some(10));
        assert_eq!(
            resolve_binding_org_roots(&[&scoped], &role_scopes),
            (vec![10], false)
        );

        // 全局绑定没配角色级范围 ⇒ 组织轴不受限
        let other = link(3, None);
        assert_eq!(
            resolve_binding_org_roots(&[&other], &role_scopes),
            (vec![], true)
        );

        // 多个绑定取并集；只要有一个全局无范围的绑定，整体不受限
        assert_eq!(
            resolve_binding_org_roots(&[&scoped, &other], &role_scopes),
            (vec![10], true)
        );
    }

    #[test]
    fn only_org_data_subjects_are_allowed_for_org_scoped_bindings() {
        assert!(subject_allowed_for_org_scoped("组织"));
        assert!(subject_allowed_for_org_scoped("组织岗位"));
        assert!(!subject_allowed_for_org_scoped("角色"));
        assert!(!subject_allowed_for_org_scoped("权限"));
    }

    #[test]
    fn subtree_matches_self_and_descendants_only() {
        assert!(is_in_subtree("001", "001"));
        assert!(is_in_subtree("001001", "001"));
        assert!(is_in_subtree("001001002", "001"));
        assert!(!is_in_subtree("002", "001"));
        assert!(!is_in_subtree("0010", "001"));
    }

    #[test]
    fn menu_apps_follow_menus_and_manual_scope_only_controls_menu_less_apps() {
        let enabled = HashSet::from([1, 2, 3, 4]);
        let with_menus = HashSet::from([1, 3]);
        // 旧的手工行明确只给 1、3，也不能收窄菜单推导出的 3；2、4 无菜单才读取。
        assert_eq!(
            collect_visible_app_ids(
                &enabled,
                &with_menus,
                vec![1, 2, 3, 4],
                vec![3, 3],
            ),
            vec![2, 3, 4]
        );
        // 菜单授权为空时，菜单应用全部隐藏，但无菜单应用的手工授权仍然有效。
        assert_eq!(
            collect_visible_app_ids(&enabled, &with_menus, vec![1, 2], Vec::new()),
            vec![2]
        );
        // 停用应用即使有菜单或手工绑定，也不能进入目录。
        let enabled = HashSet::from([1, 2]);
        assert_eq!(
            collect_visible_app_ids(&enabled, &with_menus, vec![2, 3], vec![1, 3]),
            vec![1, 2]
        );
    }

    #[tokio::test]
    async fn app_and_menu_crud_do_not_inherit_desktop_scope() {
        let ctx = AdmScopeCtx {
            user_id: 1,
            role_ids: vec![2],
            org_scoped_only: false,
            sets: AdmScopeSets {
                app_ids: Some(vec![-1]),
                ..Default::default()
            },
        };
        with_scope(ctx, async {
            assert!(AdmDataScope.condition("adm_app").is_none());
            assert!(AdmDataScope.condition("adm_menu").is_none());
        })
        .await;
    }

    #[test]
    fn empty_sets_are_transparent() {
        let sets = AdmScopeSets::default();
        assert!(sets.realm_ids.is_none());
        assert!(sets.org_ids.is_none());
        assert!(sets.user_ids.is_none());
        assert_eq!(empty_matches_nothing(vec![]), vec![-1]);
        assert_eq!(non_empty(vec![]), None);
    }
}
