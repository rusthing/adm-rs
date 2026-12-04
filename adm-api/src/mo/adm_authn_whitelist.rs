//! `SeaORM` Entity：免授权白名单
//!
//! 主键是 `svc_code + method + url`。白名单**只跳过权限点判定**，命中后仍必须
//! 完成认证；匿名入口只能由路由声明 `public`，不允许用白名单放行。
//!
//! `manual_disabled` 是「人工停用」标记：一旦置为 true，后续导入不得自动把
//! 条目重新启用，必须人工恢复。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize, Default)]
#[sea_orm(table_name = "adm_authn_whitelist")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false, unique)]
    pub id: i64,
    #[sea_orm(unique_key = "ak_svc_method_url_adm_authn_whitelist")]
    pub svc_code: String,
    #[sea_orm(unique_key = "ak_svc_method_url_adm_authn_whitelist")]
    pub method: String,
    #[sea_orm(unique_key = "ak_svc_method_url_adm_authn_whitelist")]
    pub url: String,
    pub reason: String,
    /// auto / manual
    pub source: String,
    pub enabled: bool,
    /// 人工停用；导入不得自动复活
    pub manual_disabled: bool,
    pub created_by: String,
    pub created_ms: i64,
    pub reviewed_ms: i64,
    pub updated_ms: i64,
}

impl ActiveModelBehavior for ActiveModel {}
