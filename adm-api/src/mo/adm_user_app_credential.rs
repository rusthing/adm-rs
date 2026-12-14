//! 用户个人应用凭证实体。按 app_id + user_id 唯一，禁止跨用户复用会话。

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize, Default)]
#[sea_orm(table_name = "adm_user_app_credential")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false, unique)]
    pub id: i64,
    #[sea_orm(unique_key = "ak_app_id_and_user_id_adm_user_app_credential")]
    pub app_id: i64,
    #[sea_orm(unique_key = "ak_app_id_and_user_id_adm_user_app_credential")]
    pub user_id: i64,
    pub username: Option<String>,
    pub secret_ciphertext: String,
    pub secret_nonce: String,
    pub key_version: i32,
    pub credential_version: i64,
    pub enabled: bool,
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
    #[sea_orm(
        belongs_to,
        from = "user_id",
        to = "id",
        on_update = "Restrict",
        on_delete = "Restrict"
    )]
    pub adm_user: BelongsTo<super::adm_user::Entity>,
}

impl ActiveModelBehavior for ActiveModel {}
