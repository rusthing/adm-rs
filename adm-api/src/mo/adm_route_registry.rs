//! `SeaORM` Entity：服务路由注册表
//!
//! 一条记录代表「某服务的一条真实路由」，`perm_id` 指向对账后生成的权限点。
//! `svc_code` 只在本表与网关键里出现，`adm_perm_urn.urn` 仍保持 `METHOD:/路径` 格式。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize, Default)]
#[sea_orm(table_name = "adm_route_registry")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false, unique)]
    pub id: i64,
    #[sea_orm(unique_key = "ak_svc_method_shape_adm_route_registry")]
    pub svc_code: String,
    #[sea_orm(unique_key = "ak_svc_method_shape_adm_route_registry")]
    pub method: String,
    #[sea_orm(unique_key = "ak_svc_method_shape_adm_route_registry")]
    pub route_shape: String,
    pub path_template: String,
    pub perm_id: Option<i64>,
    pub state: String,
    /// 路由级访问策略：inherit/public/authn/authz/deny/api
    pub access_policy: String,
    /// 旧上报版本摘要列，保留用于回滚；声明文件导入统一写空串。
    pub version_hash: String,
    pub first_seen_ms: i64,
    pub last_seen_ms: i64,
    pub creater_id: i64,
    pub create_ms: i64,
    pub updater_id: i64,
    pub update_ms: i64,
}

impl ActiveModelBehavior for ActiveModel {}
