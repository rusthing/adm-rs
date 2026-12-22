use std::borrow::Cow;

use crate::dto::{AdmRoleUserAddDto, AdmRoleUserModifyDto};
use crate::mo::adm_org;
use robotech::dao::DaoError;
use robotech::macros::svc;
use sea_orm::EntityTrait;
use validator::ValidationError;

/// # 角色用户服务
///
/// 角色与用户的多对多授权关系；`org_id` 为空表示全局绑定，非空表示该绑定只在
/// 该组织及其子树内生效。唯一性与外键由数据库保证，服务层只校验组织存在且启用。
#[svc(before_add = validate_org_on_add, before_modify = validate_org_on_modify)]
pub struct AdmRoleUserSvc;

fn invalid_org(message: impl Into<String>) -> SvcError {
    SvcError::Validation(
        ValidationError::new("role_user_org").with_message(Cow::Owned(message.into())),
    )
}

/// 新增时校验组织；`org_id` 为空表示全局绑定，不需要校验。
#[allow(clippy::result_large_err)]
async fn validate_org_on_add<C>(
    dto: AdmRoleUserAddDto,
    db: &C,
) -> Result<AdmRoleUserAddDto, SvcError>
where
    C: ConnectionTrait + Sync,
{
    if let Some(Some(org_id)) = dto.org_id {
        ensure_enabled_org(org_id.value() as i64, db).await?;
    }
    Ok(dto)
}

/// 修改时只在请求带了 `org_id` 时校验；没带表示不改组织范围。
#[allow(clippy::result_large_err)]
async fn validate_org_on_modify<C>(
    dto: AdmRoleUserModifyDto,
    db: &C,
) -> Result<AdmRoleUserModifyDto, SvcError>
where
    C: ConnectionTrait + Sync,
{
    if let Some(Some(org_id)) = dto.org_id {
        ensure_enabled_org(org_id.value() as i64, db).await?;
    }
    Ok(dto)
}

/// 组织必须存在且启用，停用的组织不能作为角色生效范围。
async fn ensure_enabled_org<C>(org_id: i64, db: &C) -> Result<(), SvcError>
where
    C: ConnectionTrait + Sync,
{
    let Some(org) = adm_org::Entity::find_by_id(org_id)
        .one(db)
        .await
        .map_err(DaoError::parse_db_err)?
    else {
        return Err(SvcError::NotFound(format!("组织 {org_id} 不存在")));
    };
    if !org.enabled {
        return Err(invalid_org(format!(
            "组织「{}」已停用，不能作为角色生效范围",
            org.name
        )));
    }
    Ok(())
}
