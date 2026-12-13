//! # 初始密码生成规则
//!
//! 创建账号留空口令、以及管理端「重置口令」时，都按这里生成的明文设置初始口令。
//! 规则参数落在 `adm_option` 六行里，页面改完立即生效；明文只在接口响应里回一次，
//! 服务端随即只保留两级 SM3 摘要。
//!
//! ## 八种方式
//!
//! | mode | 生成方式 |
//! |---|---|
//! | `fixed` | 固定口令（页面可改，库中明文可见） |
//! | `random` | 随机串，长度与字符集可配 |
//! | `login_name` | 登录名 + 随机数字尾巴 |
//! | `mobile_last` | 手机号后 N 位 |
//! | `person_code` | 人员工号 + 随机数字尾巴 |
//! | `id_card_last` | 身份证后 N 位 |
//! | `pinyin` | 姓名拼音缩写 + 随机数字尾巴 |
//! | `template` | 自定义模板，`{rand:N}` 等占位符见 [`Self::render_template`] |
//!
//! 派生类取不到源数据（纯账号没有人员档案、没填手机号等）时**退回随机口令**，
//! 不生成可预测的短口令。

use crate::utils::{
    OPTION_INIT_PASSWORD_CHARSET, OPTION_INIT_PASSWORD_FIXED, OPTION_INIT_PASSWORD_LENGTH,
    OPTION_INIT_PASSWORD_MODE, OPTION_INIT_PASSWORD_SUFFIX_LEN, OPTION_INIT_PASSWORD_TEMPLATE,
    get_option, get_option_i64,
};
use rand::Rng;

/// 固定口令缺省值，与 `[adm] default-password` 的默认值保持一致
const DEFAULT_FIXED: &str = "123456";
/// 随机口令默认长度
const DEFAULT_LENGTH: u64 = 10;
/// 派生方式默认截取位数 / 随机尾巴位数
const DEFAULT_SUFFIX_LEN: u64 = 4;
/// 自定义模板缺省值
const DEFAULT_TEMPLATE: &str = "{name}{rand:4}";
/// 生成结果上限，避免模板或超长工号拼出不可用的口令
const MAX_PASSWORD_LEN: usize = 64;

/// # 生成上下文
///
/// 从目标用户与其人员档案上取到的原始字段；缺失字段用 `None` 表示，
/// 由具体生成方式决定是回退还是报错。
#[derive(Debug, Clone, Default)]
pub struct InitPasswordContext {
    pub login_name: String,
    pub nick_name: Option<String>,
    pub mobile: Option<String>,
    pub id_card: Option<String>,
    pub person_code: Option<String>,
    pub pinyin: Option<String>,
    pub user_id: u64,
}

/// # 初始密码生成规则
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitPasswordRule {
    pub mode: String,
    pub fixed: String,
    pub length: u64,
    pub charset: String,
    pub suffix_len: u64,
    pub template: String,
}

impl Default for InitPasswordRule {
    fn default() -> Self {
        Self {
            mode: "fixed".to_string(),
            fixed: DEFAULT_FIXED.to_string(),
            length: DEFAULT_LENGTH,
            charset: "alnum".to_string(),
            suffix_len: DEFAULT_SUFFIX_LEN,
            template: DEFAULT_TEMPLATE.to_string(),
        }
    }
}

impl InitPasswordRule {
    /// # 从选项快照读取规则
    ///
    /// 任一项缺失或非法都用默认值补齐；不能让「表里少一行」把新建账号挡死。
    pub fn load() -> Self {
        let defaults = Self::default();
        let length = get_option_i64(OPTION_INIT_PASSWORD_LENGTH, defaults.length as i64);
        let suffix_len = get_option_i64(OPTION_INIT_PASSWORD_SUFFIX_LEN, defaults.suffix_len as i64);
        Self {
            mode: nonempty_option(OPTION_INIT_PASSWORD_MODE, &defaults.mode),
            fixed: nonempty_option(OPTION_INIT_PASSWORD_FIXED, &defaults.fixed),
            length: sanitize_len(length, 1, 64, defaults.length),
            charset: nonempty_option(OPTION_INIT_PASSWORD_CHARSET, &defaults.charset),
            suffix_len: sanitize_len(suffix_len, 0, 32, defaults.suffix_len),
            template: nonempty_option(OPTION_INIT_PASSWORD_TEMPLATE, &defaults.template),
        }
    }

    /// # 生成明文口令
    pub fn generate(&self, ctx: &InitPasswordContext) -> String {
        match self.mode.as_str() {
            "random" => self.random(),
            "login_name" => derive(&ctx.login_name, self.suffix_len),
            "mobile_last" => ctx
                .mobile
                .as_deref()
                .and_then(|v| last_n(v, self.suffix_len))
                .unwrap_or_else(|| self.random()),
            "person_code" => ctx
                .person_code
                .as_deref()
                .filter(|v| !v.trim().is_empty())
                .map(|v| derive(v, self.suffix_len))
                .unwrap_or_else(|| self.random()),
            "id_card_last" => ctx
                .id_card
                .as_deref()
                .and_then(|v| last_n(v, self.suffix_len))
                .unwrap_or_else(|| self.random()),
            "pinyin" => ctx
                .pinyin
                .as_deref()
                .filter(|v| !v.trim().is_empty())
                .map(|v| derive(v, self.suffix_len))
                .unwrap_or_else(|| self.random()),
            "template" => self.render_template(ctx),
            // 未知 mode（含空值）一律按固定口令处理：这是最不容易把用户锁在门外的兜底。
            _ => truncate(self.fixed.trim()),
        }
    }

    /// # 按配置的字符集与长度生成随机串
    pub fn random(&self) -> String {
        random_from(self.charset.as_str(), self.length as usize)
    }

    /// # 渲染自定义模板
    ///
    /// 支持 `{name}` / `{nickName}` / `{mobile}` / `{personCode}` / `{idCard}` /
    /// `{pinyin}` / `{userId}` / `{rand:N}`。`rand:N` 的 N 限制在 1~32；
    /// 未知占位符原样保留，避免管理员以为配置生效了实际生成空口令。
    pub fn render_template(&self, ctx: &InitPasswordContext) -> String {
        let mut out = String::new();
        let bytes = self.template.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'{' {
                if let Some(rel) = self.template[i + 1..].find('}') {
                    let end = i + 1 + rel;
                    let token = &self.template[i + 1..end];
                    let value = match token {
                        "name" => Some(ctx.login_name.clone()),
                        "nickName" => ctx.nick_name.clone(),
                        "mobile" => ctx.mobile.clone(),
                        "personCode" => ctx.person_code.clone(),
                        "idCard" => ctx.id_card.clone(),
                        "pinyin" => ctx.pinyin.clone(),
                        "userId" => Some(ctx.user_id.to_string()),
                        _ if token.starts_with("rand:") => token[5..]
                            .parse::<usize>()
                            .ok()
                            .filter(|n| (1..=32).contains(n))
                            .map(random_digits),
                        _ => None,
                    };
                    if let Some(value) = value {
                        out.push_str(&value);
                    } else {
                        out.push_str(&self.template[i..=end]);
                    }
                    i = end + 1;
                    continue;
                }
            }
            // 按字符边界推进，避免把多字节 UTF-8 从中间切开
            let ch = self.template[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
        if out.trim().is_empty() {
            self.random()
        } else {
            truncate(&out)
        }
    }
}

/// # 取非空选项值
fn nonempty_option(code: &str, default: &str) -> String {
    get_option(code)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

/// # 修正数值型选项
fn sanitize_len(value: i64, min: i64, max: i64, default: u64) -> u64 {
    if value < min || value > max {
        default
    } else {
        value as u64
    }
}

/// # 截取末尾 N 个字符
fn last_n(value: &str, n: u64) -> Option<String> {
    let count = value.chars().count();
    if n == 0 || n as usize > count {
        return None;
    }
    Some(value.chars().skip(count - n as usize).collect())
}

/// # 源值 + 随机数字尾巴
fn derive(source: &str, suffix_len: u64) -> String {
    let mut out = source.trim().to_string();
    out.push_str(&random_digits(suffix_len as usize));
    truncate(&out)
}

/// # N 位随机数字
fn random_digits(n: usize) -> String {
    random_from("digit", n)
}

/// # 按字符集生成随机串
fn random_from(charset: &str, len: usize) -> String {
    const LOWER: &[u8] = b"abcdefghijkmnpqrstuvwxyz";
    const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    const DIGIT: &[u8] = b"23456789";
    const SYMBOL: &[u8] = b"!@#$%^&*-_=+";

    let mut alphabet = Vec::new();
    match charset {
        "digit" => alphabet.extend_from_slice(DIGIT),
        "lower" => alphabet.extend_from_slice(LOWER),
        "upper" => alphabet.extend_from_slice(UPPER),
        "alpha" => {
            alphabet.extend_from_slice(LOWER);
            alphabet.extend_from_slice(UPPER);
        }
        "alnum_symbol" => {
            alphabet.extend_from_slice(LOWER);
            alphabet.extend_from_slice(UPPER);
            alphabet.extend_from_slice(DIGIT);
            alphabet.extend_from_slice(SYMBOL);
        }
        // `alnum` 与未知值都回落到这里：至少含字母和数字，不会被配成纯空格
        _ => {
            alphabet.extend_from_slice(LOWER);
            alphabet.extend_from_slice(UPPER);
            alphabet.extend_from_slice(DIGIT);
        }
    }
    let mut rng = rand::rng();
    (0..len.min(MAX_PASSWORD_LEN))
        .map(|_| alphabet[rng.random_range(0..alphabet.len())] as char)
        .collect()
}

/// # 截断到允许的最大长度
fn truncate(value: &str) -> String {
    value.trim().chars().take(MAX_PASSWORD_LEN).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> InitPasswordContext {
        InitPasswordContext {
            login_name: "zhangsan".to_string(),
            nick_name: Some("张三".to_string()),
            mobile: Some("13800138000".to_string()),
            id_card: Some("110101199001011234".to_string()),
            person_code: Some("A1001".to_string()),
            pinyin: Some("zs".to_string()),
            user_id: 42,
        }
    }

    #[test]
    fn fixed_and_random() {
        let rule = InitPasswordRule::default();
        assert_eq!(rule.generate(&ctx()), DEFAULT_FIXED);

        let rule = InitPasswordRule {
            mode: "random".to_string(),
            charset: "digit".to_string(),
            length: 8,
            ..Default::default()
        };
        let value = rule.generate(&ctx());
        assert_eq!(value.len(), 8);
        assert!(value.bytes().all(|b| DIGIT_TEST.contains(&b)));
    }

    const DIGIT_TEST: &[u8] = b"23456789";

    #[test]
    fn derived_modes() {
        let rule = InitPasswordRule {
            mode: "mobile_last".to_string(),
            suffix_len: 4,
            ..Default::default()
        };
        assert_eq!(rule.generate(&ctx()), "8000");

        let rule = InitPasswordRule {
            mode: "id_card_last".to_string(),
            suffix_len: 6,
            ..Default::default()
        };
        assert_eq!(rule.generate(&ctx()), "011234");

        let rule = InitPasswordRule {
            mode: "login_name".to_string(),
            suffix_len: 3,
            ..Default::default()
        };
        let value = rule.generate(&ctx());
        assert!(value.starts_with("zhangsan"));
        assert_eq!(value.len(), "zhangsan".len() + 3);
    }

    #[test]
    fn missing_source_falls_back_to_random() {
        let rule = InitPasswordRule {
            mode: "person_code".to_string(),
            charset: "lower".to_string(),
            length: 12,
            ..Default::default()
        };
        let value = rule.generate(&InitPasswordContext::default());
        assert_eq!(value.len(), 12);
        assert_ne!(value, DEFAULT_FIXED);
    }

    #[test]
    fn template_placeholders() {
        let rule = InitPasswordRule {
            mode: "template".to_string(),
            template: "{pinyin}{rand:4}".to_string(),
            ..Default::default()
        };
        let value = rule.generate(&ctx());
        assert!(value.starts_with("zs"));
        assert_eq!(value.len(), 6);

        let rule = InitPasswordRule {
            mode: "template".to_string(),
            template: "{userId}-{unknown}".to_string(),
            ..Default::default()
        };
        assert_eq!(rule.generate(&ctx()), "42-{unknown}");
    }

    #[test]
    fn sanitize_bounds() {
        assert_eq!(sanitize_len(-1, 1, 64, 10), 10);
        assert_eq!(sanitize_len(1000, 1, 64, 10), 10);
        assert_eq!(sanitize_len(0, 0, 32, 4), 0);
    }
}
