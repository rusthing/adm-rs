//! # 初始密码生成规则 DTO
//!
//! 参数全部是字符串/数字，手写 DTO 而不走 `#[crud_dto]`：规则不是一张表，
//! 六个字段分别落进 `adm_option` 六行。

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// # 保存初始密码生成规则
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmInitPasswordRuleDto {
    /// 生成方式，见 `AdmInitPasswordRuleVo::mode`
    pub mode: String,
    /// 固定口令明文
    pub fixed: String,
    /// 随机串长度，1~64
    pub length: u64,
    /// 随机字符集，见 `AdmInitPasswordRuleVo::charset`
    pub charset: String,
    /// 派生方式追加的随机数字位数，0~32
    pub suffix_len: u64,
    /// 自定义模板，最长 200 字符
    pub template: String,
}
