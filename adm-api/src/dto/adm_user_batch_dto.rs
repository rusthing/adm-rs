//! # 用户批量启停 DTO
//!
//! 一次最多 500 个账号；ID 用字符串承接前端雪花 ID，避免 JSON Number 精度丢失。

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmUserBatchEnabledDto {
    /// 目标用户 ID 列表
    pub ids: Vec<String>,
    /// true 启用，false 停用
    pub enabled: bool,
}
