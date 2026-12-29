//! # 通用列表导入代理 VO
//!
//! 对外仍是 adm 统一的 `Ro.extra` 信封：模板 / 预览 / 执行回执 / 执行状态。
//! 与 IEH 能力面的 VO 同构（camelCase），可直接承接 IEH 返回的 `extra`。

use robotech::api::U64;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// 导入源文件上传回执
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmImportUploadVo {
    /// IEH 文件 ID
    pub file_id: U64,
    /// 原始文件名
    pub name: String,
    /// 字节数
    pub size: U64,
}

/// 导入模板文件（一行表头，Base64 内联返回）
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmImportTemplateVo {
    /// 模板文件名
    pub name: String,
    /// 文件媒体类型
    pub content_type: String,
    /// 字节数
    pub size: U64,
    /// 文件内容（Base64 标准编码）
    pub base64: String,
}

/// 导入预览：按列映射解析后的样例，不写库
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmImportPreviewVo {
    /// 目标列（每列映射的 `target`）
    pub columns: Vec<String>,
    /// 样本行（全部转成文本；null 为空串）
    pub rows: Vec<Vec<String>>,
    /// 解析 / 转换问题（预览仍返回 200，问题逐条列在这里）
    pub messages: Vec<String>,
    /// 源数据行数
    pub total_rows: U64,
}

/// 导入执行回执
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmImportRunVo {
    /// IEH 执行记录 ID
    pub run_id: U64,
}

/// 导入执行状态
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmImportRunStatusVo {
    /// IEH 执行记录 ID
    pub id: U64,
    /// 0 运行中 / 1 成功 / 2 部分成功 / 3 失败
    pub status: i16,
    /// 源数据行数
    pub total_rows: i64,
    /// 成功行数
    pub success_rows: i64,
    /// 失败行数
    pub failed_rows: i64,
    /// 失败原因（整次失败 / 部分失败时）
    #[serde(default)]
    pub error_msg: Option<String>,
}
