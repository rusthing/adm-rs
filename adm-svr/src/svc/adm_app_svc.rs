use crate::mo::adm_app;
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
    if let Some(app_ids) = crate::svc::current_scope()
        .and_then(|ctx| ctx.sets.app_ids.clone())
    {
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
        Ok(rows
            .into_iter()
            .map(|row| AdmAppDirectoryVo {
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
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svc::{AdmScopeCtx, AdmScopeSets, with_scope};
    use sea_orm::{DatabaseBackend, QueryTrait};

    fn ctx(app_ids: Option<Vec<i64>>) -> AdmScopeCtx {
        AdmScopeCtx {
            user_id: 1,
            role_ids: vec![2],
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
        assert!(where_clause.contains("\"adm_app\".\"id\" IN (-1)"), "{statement}");
        assert!(where_clause.contains("client_type"), "{statement}");
    }

    #[tokio::test]
    async fn directory_is_filtered_by_app_scope() {
        let statement = sql(Some(vec![7, 8]), None).await;
        let where_clause = predicate(&statement);
        assert!(where_clause.contains("\"adm_app\".\"id\" IN (7, 8)"), "{statement}");
        assert!(!where_clause.contains("client_type"), "{statement}");
    }
}
