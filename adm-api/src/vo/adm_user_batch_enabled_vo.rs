//! # 用户批量启停结果 VO

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmUserBatchEnabledVo {
    /// 实际更新的账号数
    pub updated: u64,
}
