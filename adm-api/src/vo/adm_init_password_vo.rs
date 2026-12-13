//! # 初始密码生成规则 VO
//!
//! 规则参数存在 `adm_option` 里，页面可改、改完热生效。固定的初始口令也在其中：
//! 这是用户的明确选择（「也放页面 option」），代价是能读选项的管理员能看到明文，
//! 已在页面文案里注明。
//!
//! 生成的明文只在 [`AdmInitPasswordVo`] 里回一次，服务端只留摘要，不再提供回看。

use robotech::api::U64;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// # 初始密码生成规则
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmInitPasswordRuleVo {
    /// 生成方式：fixed / random / login_name / mobile_last / person_code / id_card_last / pinyin / template
    pub mode: String,
    /// 固定口令明文；只有 `mode=fixed` 时使用
    pub fixed: String,
    /// 随机串长度；随机与派生方式追加的随机尾巴都用它之外的 `suffix_len`
    pub length: U64,
    /// 随机字符集：digit / lower / upper / alpha / alnum / alnum_symbol
    pub charset: String,
    /// 派生方式追加的随机数字位数；0 = 不追加
    pub suffix_len: U64,
    /// 自定义模板，支持 `{name}` / `{nickName}` / `{mobile}` / `{personCode}` / `{idCard}` / `{pinyin}` / `{userId}` / `{rand:N}`
    pub template: String,
}

/// # 一次生成的初始口令
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdmInitPasswordVo {
    /// 目标用户 ID
    pub user_id: U64,
    /// 明文口令，**仅本次返回**，关闭弹窗后无法找回，只能重新生成
    pub password: String,
    /// 本次实际采用的生成方式（配置缺失时可能回落到默认值）
    pub mode: String,
}
