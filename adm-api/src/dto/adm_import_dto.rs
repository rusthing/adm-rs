//! # 通用列表导入代理 DTO
//!
//! 列表工具栏「导入」走「浏览器 → adm 代理 → IEH 数据面导入（校验回调）→ 业务新增接口」：
//! 1. `template` 生成导入模板，`upload` 把源文件挂到 IEH 文件台账；
//! 2. `preview` 按列映射做解析与类型校验（不落库）；
//! 3. `run` 发起数据面导入，IEH 分批回调 `/adm/import/callback/{token}`，由 adm 逐行
//!    转发到目标服务的新增接口（沿用该接口原有的校验、审计与权限口径）；
//! 4. `run/{id}` 查执行结果，`run/{id}/errors/download` 下载行级错误。
//!
//! `columnJson` 与 IEH 任务列映射同构（`ColumnMapping` 数组字符串）：`source` 是文件表头、
//! `target` 是业务字段名（camelCase）、`kind` 是类型编码（0 文本 / 1 整数 / 2 小数 /
//! 3 布尔 / 4 时间）。

use robotech::api::U64;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// 导入模板下载
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmImportTemplateDto {
    /// 输出格式：csv / xlsx（缺省 xlsx）
    #[serde(default)]
    pub format: Option<String>,
    /// 列映射 JSON（与 IEH 列映射同构）
    pub column_json: String,
    /// XLSX 工作表名（可选）
    #[serde(default)]
    pub sheet_name: Option<String>,
    /// 表头行（1 开始；缺省 1）
    #[serde(default)]
    pub header_row: Option<u32>,
}

/// 导入预览（解析 + 列校验，不落库）
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmImportPreviewDto {
    /// 已上传到 IEH 的导入源文件 ID
    pub file_id: U64,
    /// 文件格式：csv / xlsx
    pub format: String,
    /// 列映射 JSON
    pub column_json: String,
    /// Excel 工作表名（为空取第一个 sheet）
    #[serde(default)]
    pub sheet_name: Option<String>,
    /// 表头行（1 开始）
    #[serde(default)]
    pub header_row: Option<u32>,
    /// 数据起始行（1 开始；0=表头下一行）
    #[serde(default)]
    pub data_start_row: Option<u32>,
    /// CSV 编码：0=UTF-8，1=GBK（缺省 UTF-8）
    #[serde(default)]
    pub encoding: Option<i16>,
    /// CSV 分隔符（缺省逗号）
    #[serde(default)]
    pub delimiter: Option<String>,
    /// 预览行数（默认 10，上限 200）
    #[serde(default)]
    pub sample_rows: Option<u32>,
}

/// 导入执行目标：业务服务的新增接口
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmImportTargetDto {
    /// 目标服务：服务代号（如 `alarm`）、路由注册表服务码（`alarm-svr`）或注册中心实例名（`alarm-svr`）三者任一
    pub service: String,
    /// 目标服务的新增接口路径（服务内路径，如 `/alarm/event-group`）
    pub add_path: String,
}

/// 发起导入执行
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmImportRunDto {
    /// 已上传到 IEH 的导入源文件 ID
    pub file_id: U64,
    /// 文件格式：csv / xlsx
    pub format: String,
    /// 列映射 JSON
    pub column_json: String,
    /// 回调落库目标
    pub target: AdmImportTargetDto,
    /// Excel 工作表名（为空取第一个 sheet）
    #[serde(default)]
    pub sheet_name: Option<String>,
    /// 表头行（1 开始）
    #[serde(default)]
    pub header_row: Option<u32>,
    /// 数据起始行（1 开始；0=表头下一行）
    #[serde(default)]
    pub data_start_row: Option<u32>,
    /// CSV 编码：0=UTF-8，1=GBK（缺省 UTF-8）
    #[serde(default)]
    pub encoding: Option<i16>,
    /// CSV 分隔符（缺省逗号）
    #[serde(default)]
    pub delimiter: Option<String>,
    /// 回调单批行数（缺省 20，范围 1..=100；一批必须在一回调时限内转发完，不宜过大）
    #[serde(default)]
    pub batch_size: Option<i32>,
    /// 幂等业务键（可选）
    #[serde(default)]
    pub biz_key: Option<String>,
}
