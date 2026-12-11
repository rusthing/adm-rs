use crate::mo::{adm_perm, adm_perm_urn, adm_role, adm_role_perm};
use adm_api::vo::AdmRoleOptionVo;
use robotech::dao::DaoError;
use robotech::db::get_db_conn;
use robotech::macros::sortable;
use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder};

/// # 角色服务
///
/// 排序值由服务端维护：新增取同一分组 `max(sort_order) + 1`；修改时忽略客户端传入值，
/// 改分组时新分组追加末尾、旧分组后续记录前移；删除后同分组后续记录前移，
/// 批量删除只对出现空洞的分组整组重算。
#[sortable(kind = "flat", spec = "crate::svc::SORT_ROLE", group = "group_id")]
pub struct AdmRoleSvc;

impl AdmRoleSvc {
    /// 当前请求角色是否拥有指定权限。
    ///
    /// 直接查启用角色的权限绑定，不依赖网关 `authz` 模式，也不依赖可能尚未刷新的
    /// URN 总表。数据库失败必须向上返回，调用方按 fail-closed 处理。
    pub async fn current_has_perm(perm_id: i64) -> Result<bool, SvcError> {
        let Some(ctx) = crate::svc::current_scope() else {
            return Ok(false);
        };
        if ctx.role_ids.is_empty() {
            return Ok(false);
        }
        let db = get_db_conn()?;
        let perm_enabled = adm_perm::Entity::find_by_id(perm_id)
            .filter(adm_perm::Column::Enabled.eq(true))
            .one(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?
            .is_some();
        if !perm_enabled {
            return Ok(false);
        }
        let binding_count = adm_role_perm::Entity::find()
            .filter(adm_role_perm::Column::RoleId.is_in(ctx.role_ids))
            .filter(adm_role_perm::Column::PermId.eq(perm_id))
            .count(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        Ok(binding_count > 0)
    }

    /// 当前请求是否持有某个已启用 URN 对应的权限。
    pub async fn current_has_urn(urn: &str) -> Result<bool, SvcError> {
        let db = get_db_conn()?;
        let Some(urn_row) = adm_perm_urn::Entity::find()
            .filter(adm_perm_urn::Column::Urn.eq(urn))
            .filter(adm_perm_urn::Column::Enabled.eq(true))
            .one(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?
        else {
            return Ok(false);
        };
        Self::current_has_perm(urn_row.perm_id).await
    }

    /// 全部启用角色的最小选项，供桌面布局管理员选择目标角色。
    ///
    /// 角色属于功能授权资产，不挂领域/组织数据范围；调用方必须先校验桌面布局权限。
    pub async fn desktop_layout_options() -> Result<Vec<AdmRoleOptionVo>, SvcError> {
        let db = get_db_conn()?;
        let rows = adm_role::Entity::find()
            .filter(adm_role::Column::Enabled.eq(true))
            .order_by_asc(adm_role::Column::SortOrder)
            .order_by_asc(adm_role::Column::Id)
            .all(db.as_ref())
            .await
            .map_err(DaoError::parse_db_err)?;
        Ok(rows
            .into_iter()
            .map(|row| AdmRoleOptionVo {
                id: (row.id as u64).into(),
                name: row.name,
                sort_order: row.sort_order,
            })
            .collect())
    }
}
