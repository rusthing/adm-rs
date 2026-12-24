//! # 审计日志导出 DTO
//!
//! 导出始终以当前列表的筛选条件为准：`query` 是列表检索参数（不含分页），
//! `columns` 是可见业务列的顺序，`format` 只允许 `csv` / `xlsx`。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmLogExportDto {
    /// 导出格式：csv / xlsx
    pub format: String,
    /// 导出列（按展示顺序）；为空时导出全部列
    #[serde(default)]
    pub columns: Vec<String>,
    /// 列表检索条件，与 `GET .../search/page` 的查询串同一口径
    #[serde(default)]
    pub query: HashMap<String, String>,
}
