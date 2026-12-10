use crate::mo::adm_app;
use crate::vo::AdmAppDirectoryVo;
use robotech::dao::DaoError;
use robotech::db::get_db_conn;
use robotech::macros::sortable;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder};

/// # 应用服务
///
/// 排序值由服务端维护：新增取全表 `max(sort_order) + 1`；修改时忽略客户端传入值；
/// 删除后后续记录前移，批量删除只对出现空洞的整表重算。
/// 应用是全局配置，与领域无关，排序不按领域分组。
#[sortable(kind = "flat", spec = "crate::svc::SORT_APP")]
pub struct AdmAppSvc;

impl AdmAppSvc {
    /// # 应用目录
    ///
    /// 消费方按端拉取的只读视图：只取启用行，`sort_order` 升序、`id` 兜底
    /// （`sort_order` 在重排的中间态可能撞值，靠 id 保证顺序稳定，不抖动）。
    ///
    /// `client_type` 不传返回全部端：uiam 桌面壳要先按端分组再渲染，
    /// 一次拉全量比按端发四次请求省事，也避免各端数据不同步。
    pub async fn directory(
        client_type: Option<i16>,
    ) -> Result<Vec<AdmAppDirectoryVo>, ::robotech::svc::SvcError> {
        let db = get_db_conn()?;
        let mut query = adm_app::Entity::find().filter(adm_app::Column::Enabled.eq(true));
        if let Some(client_type) = client_type {
            query = query.filter(adm_app::Column::ClientType.eq(client_type));
        }
        let rows = query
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
