//! `SeaORM` Entity for 组织岗位任职
//!
//! 一条记录表示「某人在某组织担任某岗位」。OA 的审批人不是写死账号，而是岗位：
//! 财务部的主管只对财务部的单据负责。`adm_role_user` 只表达「谁是部门主管」这个
//! 全局身份，没有组织维度；`adm_role_org_scope` 只表达「这个岗位在哪些组织范围内
//! 生效」，同样没有把人和组织绑在一起。两表组合会让「所有部门主管对所有部门生效」，
//! 因此这里补一张三元组表，把 组织 × 人 × 岗位 绑死。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize, Default)]
#[sea_orm(table_name = "adm_org_user_role")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false, unique)]
    pub id: i64,
    #[sea_orm(unique_key = "ak_org_id_and_user_id_and_role_id_adm_org_user_role")]
    pub org_id: i64,
    #[sea_orm(unique_key = "ak_org_id_and_user_id_and_role_id_adm_org_user_role")]
    pub user_id: i64,
    #[sea_orm(unique_key = "ak_org_id_and_user_id_and_role_id_adm_org_user_role")]
    pub role_id: i64,
    pub creater_id: i64,
    pub create_ms: i64,
    pub updater_id: i64,
    pub update_ms: i64,
    #[sea_orm(
        belongs_to,
        from = "org_id",
        to = "id",
        on_update = "Restrict",
        on_delete = "Restrict"
    )]
    pub adm_org: BelongsTo<super::adm_org::Entity>,
    #[sea_orm(
        belongs_to,
        from = "user_id",
        to = "id",
        on_update = "Restrict",
        on_delete = "Restrict"
    )]
    pub adm_user: BelongsTo<super::adm_user::Entity>,
    #[sea_orm(
        belongs_to,
        from = "role_id",
        to = "id",
        on_update = "Restrict",
        on_delete = "Restrict"
    )]
    pub adm_role: BelongsTo<super::adm_role::Entity>,
}

impl ActiveModelBehavior for ActiveModel {}
