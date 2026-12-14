//! 应用访问认证策略实体。非敏感配置与秘密分表保存。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize, Default)]
#[sea_orm(table_name = "adm_app_auth")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false, unique)]
    pub id: i64,
    #[sea_orm(unique)]
    pub app_id: i64,
    pub adapter: String,
    pub open_mode: String,
    pub personal_enabled: bool,
    pub shared_enabled: bool,
    pub allow_shared_fallback: bool,
    pub config_json: Option<String>,
    pub credential_version: i64,
    pub last_test_status: Option<String>,
    pub last_test_message: Option<String>,
    pub last_test_ms: Option<i64>,
    pub creater_id: i64,
    pub create_ms: i64,
    pub updater_id: i64,
    pub update_ms: i64,
    #[sea_orm(
        belongs_to,
        from = "app_id",
        to = "id",
        on_update = "Restrict",
        on_delete = "Restrict"
    )]
    pub adm_app: BelongsTo<super::adm_app::Entity>,
}

impl ActiveModelBehavior for ActiveModel {}
