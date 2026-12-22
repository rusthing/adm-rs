use crate::mo::{adm_app, adm_app_auth, adm_app_shared_credential, adm_user_app_credential};
use crate::vo::AdmAppDirectoryVo;
use robotech::dao::DaoError;
use robotech::db::get_db_conn;
use robotech::macros::sortable;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder, Select};

/// # 应用服务
///
/// 排序值由服务端维护：新增取全表 `max(sort_order) + 1`；修改时忽略客户端传入值；
/// 删除后后续记录前移，批量删除只对出现空洞的整表重算。
/// 应用是全局配置，与领域无关，排序不按领域分组。
#[sortable(kind = "flat", spec = "crate::svc::SORT_APP")]
pub struct AdmAppSvc;

/// # 目录查询构造器
///
/// `require_auth` 已把当前用户的角色可见范围算好放进 task_local；目录是裸
/// SeaORM 查询，不经过 `#[dao]` 的自动条件注入，所以这里显式叠加一次
/// `adm_app` 轴的数据范围。请求上下文总是携带解析后的应用集合；
/// 只有没有请求上下文的后台任务才不加应用条件。
fn directory_query(client_type: Option<i16>) -> Select<adm_app::Entity> {
    let mut query = adm_app::Entity::find().filter(adm_app::Column::Enabled.eq(true));
    if let Some(client_type) = client_type {
        query = query.filter(adm_app::Column::ClientType.eq(client_type));
    }
    if let Some(app_ids) = crate::svc::current_scope().and_then(|ctx| ctx.sets.app_ids.clone()) {
        query = query.filter(adm_app::Column::Id.is_in(app_ids));
    }
    query
}

impl AdmAppSvc {
    /// # 应用目录
    ///
    /// 消费方按端拉取的只读视图：只取启用行，`sort_order` 升序、`id` 兜底
    /// （`sort_order` 在重排的中间态可能撞值，靠 id 保证顺序稳定，不抖动）。
    ///
    /// `client_type` 不传返回全部端：uiam 桌面壳要先按端分组再渲染，
    /// 一次拉全量比按端发四次请求省事，也避免各端数据不同步。
    ///
    /// 同时按当前角色的应用可见范围收窄：显式白名单优先；未配置的角色按
    /// 已授权菜单所属应用推导；多个角色取并集，无菜单应用需显式授权。
    pub async fn directory(
        client_type: Option<i16>,
    ) -> Result<Vec<AdmAppDirectoryVo>, ::robotech::svc::SvcError> {
        let db = get_db_conn()?;
        let rows = directory_query(client_type)
            .order_by_asc(adm_app::Column::SortOrder)
            .order_by_asc(adm_app::Column::Id)
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let auths = adm_app_auth::Entity::find()
            .filter(adm_app_auth::Column::AppId.is_in(rows.iter().map(|row| row.id)))
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let app_ids = rows.iter().map(|row| row.id).collect::<Vec<_>>();
        let mut auth_by_app = auths
            .into_iter()
            .map(|row| (row.app_id, row))
            .collect::<std::collections::HashMap<_, _>>();
        // 目录只回传“是否已配置”，不回传共享用户名、测试详情或任何秘密。
        let shared = adm_app_shared_credential::Entity::find()
            .filter(adm_app_shared_credential::Column::AppId.is_in(app_ids.clone()))
            .filter(adm_app_shared_credential::Column::Enabled.eq(true))
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        let shared_configured = shared
            .into_iter()
            .map(|row| row.app_id)
            .collect::<std::collections::HashSet<_>>();
        let user_id = crate::svc::current_scope().map(|ctx| ctx.user_id as i64);
        let personal_configured = if let Some(user_id) = user_id {
            let personal = adm_user_app_credential::Entity::find()
                .filter(adm_user_app_credential::Column::AppId.is_in(app_ids))
                .filter(adm_user_app_credential::Column::UserId.eq(user_id))
                .filter(adm_user_app_credential::Column::Enabled.eq(true))
                .all(db.as_ref())
                .await
                .map_err(DaoError::parse_db_err)?;
            Some(
                personal
                    .into_iter()
                    .map(|row| row.app_id)
                    .collect::<std::collections::HashSet<_>>(),
            )
        } else {
            None
        };
        Ok(rows
            .into_iter()
            .map(|row| {
                let auth = auth_by_app.remove(&row.id);
                AdmAppDirectoryVo {
                    app_id: robotech::api::U64(row.id as u64),
                    code: row.code,
                    name: row.name,
                    client_type: row.client_type,
                    kind: row.kind,
                    home_url: row.home_url,
                    icon: row.icon,
                    remote_name: row.remote_name,
                    remote_module: row.remote_module,
                    remote_entry: row.remote_entry,
                    sort_order: row.sort_order,
                    remark: row.remark,
                    auth_adapter: auth.as_ref().map(|item| item.adapter.clone()),
                    open_mode: auth.as_ref().map(|item| item.open_mode.clone()),
                    personal_enabled: auth.as_ref().map(|item| item.personal_enabled),
                    personal_configured: personal_configured
                        .as_ref()
                        .map(|ids| ids.contains(&row.id)),
                    shared_enabled: auth.as_ref().map(|item| item.shared_enabled),
                    shared_configured: Some(
                        auth.as_ref().is_some_and(|item| item.shared_enabled)
                            && shared_configured.contains(&row.id),
                    ),
                    allow_shared_fallback: auth.map(|item| item.allow_shared_fallback),
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svc::{AdmScopeCtx, AdmScopeSets, with_scope};
    use robotech::api::U64;
    use sea_orm::{DatabaseBackend, QueryTrait};

    fn ctx(app_ids: Option<Vec<i64>>) -> AdmScopeCtx {
        AdmScopeCtx {
            user_id: 1,
            role_ids: vec![2],
            org_scoped_only: false,
            sets: AdmScopeSets {
                app_ids,
                ..Default::default()
            },
        }
    }

    async fn sql(app_ids: Option<Vec<i64>>, client_type: Option<i16>) -> String {
        with_scope(ctx(app_ids), async {
            directory_query(client_type)
                .build(DatabaseBackend::Postgres)
                .to_string()
        })
        .await
    }

    fn predicate(statement: &str) -> &str {
        statement.split(" WHERE ").nth(1).unwrap_or_default()
    }

    #[test]
    fn directory_serializes_only_non_secret_desktop_fields() {
        let vo = AdmAppDirectoryVo {
            app_id: U64(9_007_199_254_740_993),
            code: "demo".into(),
            name: "Demo".into(),
            client_type: 1,
            kind: 1,
            home_url: Some("/demo/".into()),
            icon: None,
            remote_name: None,
            remote_module: None,
            remote_entry: None,
            sort_order: 1,
            remark: None,
            auth_adapter: Some("basic".into()),
            open_mode: Some("iframe".into()),
            personal_enabled: Some(true),
            personal_configured: Some(false),
            shared_enabled: Some(true),
            shared_configured: Some(true),
            allow_shared_fallback: Some(false),
        };
        let value = serde_json::to_value(vo).unwrap();
        assert_eq!(value["appId"], "9007199254740993");
        for forbidden in [
            "secret",
            "secretCiphertext",
            "secretNonce",
            "configJson",
            "sharedUsername",
            "sharedLastTestMessage",
            "createrId",
            "updaterId",
        ] {
            assert!(value.get(forbidden).is_none(), "目录不得包含 {forbidden}");
        }
        assert_eq!(value["sharedConfigured"], true);
        assert_eq!(value["personalConfigured"], false);
    }

    #[tokio::test]
    async fn directory_without_request_context_has_no_app_predicate() {
        let statement = directory_query(Some(1))
            .build(DatabaseBackend::Postgres)
            .to_string();
        let where_clause = predicate(&statement);
        assert!(where_clause.contains("enabled"), "{statement}");
        assert!(where_clause.contains("client_type"), "{statement}");
        assert!(!where_clause.contains("\"adm_app\".\"id\""), "{statement}");
    }

    #[tokio::test]
    async fn directory_with_empty_app_scope_matches_nothing() {
        let statement = sql(Some(vec![-1]), Some(1)).await;
        let where_clause = predicate(&statement);
        assert!(
            where_clause.contains("\"adm_app\".\"id\" IN (-1)"),
            "{statement}"
        );
        assert!(where_clause.contains("client_type"), "{statement}");
    }

    #[tokio::test]
    async fn directory_is_filtered_by_app_scope() {
        let statement = sql(Some(vec![7, 8]), None).await;
        let where_clause = predicate(&statement);
        assert!(
            where_clause.contains("\"adm_app\".\"id\" IN (7, 8)"),
            "{statement}"
        );
        assert!(!where_clause.contains("client_type"), "{statement}");
    }
}
