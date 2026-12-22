use std::borrow::Cow;

use crate::dto::{AdmOrgUserRoleAddDto, AdmOrgUserRoleModifyDto};
use crate::mo::{adm_role, adm_role_group};
use robotech::dao::DaoError;
use robotech::macros::svc;
// `SvcError`、`ConnectionTrait` 由 `#[svc]` 注入，这里不能重复 use（E0252）。
use sea_orm::EntityTrait;
use validator::ValidationError;

/// 岗位角色分组的根节点名称。
///
/// 约定：角色分组树里根节点名为「岗位」的那一支（含子分组）下的启用角色才是岗位；
/// 组织岗位任职只能引用这些角色。其余分组（管理 / 审计 / 业务分组）是权限角色。
pub const POSITION_ROLE_GROUP_NAME: &str = "岗位";

/// # 组织岗位任职服务
///
/// 三元组 `(org_id, user_id, role_id)` 的唯一性与外键由数据库保证；服务层只多一道
/// 业务校验：`role_id` 必须是角色分组「岗位」（含子分组）下的启用角色，避免把
/// 平台管理员 / 审计员这类权限角色误配成岗位。
///
/// 这张表是 OA 审批人的事实源——`smw` 的 `org_leader` 解析器按组织树前缀查
/// 「本组织最近上级组织里担任该岗位的人」，因此写入口必须只允许「在岗的人」
/// 出现在这里，不在岗要删行，不要用 `enabled` 之类的软开关代替。
#[svc(before_add = validate_position_on_add, before_modify = validate_position_on_modify)]
pub struct AdmOrgUserRoleSvc;

fn invalid_position(message: impl Into<String>) -> SvcError {
    SvcError::Validation(
        ValidationError::new("position_role").with_message(Cow::Owned(message.into())),
    )
}

/// 新增时校验岗位角色；`role_id` 缺失交给 AddDto 的必填校验。
#[allow(clippy::result_large_err)]
async fn validate_position_on_add<C>(
    dto: AdmOrgUserRoleAddDto,
    db: &C,
) -> Result<AdmOrgUserRoleAddDto, SvcError>
where
    C: ConnectionTrait + Sync,
{
    if let Some(role_id) = dto.role_id {
        ensure_position_role(role_id.value() as i64, db).await?;
    }
    Ok(dto)
}

/// 修改时只在请求带了 `role_id` 时校验岗位角色；没带表示不改岗位。
#[allow(clippy::result_large_err)]
async fn validate_position_on_modify<C>(
    dto: AdmOrgUserRoleModifyDto,
    db: &C,
) -> Result<AdmOrgUserRoleModifyDto, SvcError>
where
    C: ConnectionTrait + Sync,
{
    if let Some(role_id) = dto.role_id {
        ensure_position_role(role_id.value() as i64, db).await?;
    }
    Ok(dto)
}

/// 角色分组是否处于启用状态：自身启用且全部祖先节点启用（与前端 `activeTree` 同口径）。
fn group_is_active(group: &adm_role_group::Model, groups: &[adm_role_group::Model]) -> bool {
    if !group.enabled {
        return false;
    }
    let mut depth = group.tree_code.len() / 3;
    while depth > 1 {
        depth -= 1;
        let prefix = &group.tree_code[..depth * 3];
        match groups.iter().find(|parent| parent.tree_code == prefix) {
            Some(parent) if parent.enabled => {}
            _ => return false,
        }
    }
    true
}

/// 分组是否落在「岗位」根分组及其子孙范围内（tree_code 每层 3 位，按整层前缀判定）。
fn group_in_position_subtree(group: &adm_role_group::Model, root: &adm_role_group::Model) -> bool {
    let extra = group.tree_code.len().saturating_sub(root.tree_code.len());
    group.tree_code.len() >= root.tree_code.len()
        && extra % 3 == 0
        && group.tree_code.starts_with(&root.tree_code)
}

/// 校验角色是「岗位」角色分组下的启用角色。
async fn ensure_position_role<C>(role_id: i64, db: &C) -> Result<(), SvcError>
where
    C: ConnectionTrait + Sync,
{
    let groups = adm_role_group::Entity::find()
        .all(db)
        .await
        .map_err(DaoError::parse_db_err)?;
    let Some(root) = groups.iter().find(|group| {
        group.tree_code.len() == 3 && group.name == POSITION_ROLE_GROUP_NAME && group.enabled
    }) else {
        return Err(invalid_position(format!(
            "未找到启用的「{POSITION_ROLE_GROUP_NAME}」角色分组，请先在角色管理里创建并启用"
        )));
    };
    let Some(role) = adm_role::Entity::find_by_id(role_id)
        .one(db)
        .await
        .map_err(DaoError::parse_db_err)?
    else {
        return Err(SvcError::NotFound(format!("角色 {role_id} 不存在")));
    };
    if !role.enabled {
        return Err(invalid_position(format!(
            "岗位角色「{}」已停用，请先启用或换一个岗位",
            role.name
        )));
    }
    let Some(group) = groups.iter().find(|group| group.id == role.group_id) else {
        return Err(invalid_position(format!(
            "角色「{}」所属角色分组不存在，不能作为岗位",
            role.name
        )));
    };
    if !group_in_position_subtree(group, root) || !group_is_active(group, &groups) {
        return Err(invalid_position(format!(
            "角色「{}」不在「{POSITION_ROLE_GROUP_NAME}」角色分组下，不能作为岗位",
            role.name
        )));
    }
    Ok(())
}
