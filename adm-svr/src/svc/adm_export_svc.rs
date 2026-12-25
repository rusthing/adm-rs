//! # 审计日志导出服务
//!
//! 导出链路固定为「adm 产数 → IEH 渲染/台账 → adm 代理下载」：
//! 1. 复用列表同一套 Bean Searcher 检索参数与数据范围，查询当前筛选结果；
//! 2. 只允许导出白名单内的列，并把时间、用户、字典值转成可读文本；
//! 3. 通过注册中心发现 `ieh-svr`，调用数据面能力 `POST /ieh/cap/export/render`
//!    生成 CSV / XLSX（IEH 负责文件渲染、`ieh_run/ieh_file` 台账与对象存储）；
//! 4. 用同一操作者身份从 IEH 取回文件字节，由 adm 返回给浏览器；
//!    浏览器不直连 IEH 能力面，也不需要额外的 IEH 权限。

use crate::dao::{
    AdmLockLogDao, AdmLoginFailLogDao, AdmLoginLogDao, AdmOpLogDao, AdmOpTypeDao, AdmPersonDao,
    AdmUserDao,
};
use crate::dto::{AdmLogExportDto, AdmUiExportRenderDto};
use crate::mo::{
    adm_lock_log, adm_login_fail_log, adm_login_log, adm_op_log, adm_op_type, adm_person, adm_user,
};
use chrono::FixedOffset;
use robotech::dao::SearchParams;
use robotech::micro_svc::{choose_instance, instance_base_url};
use robotech::svc::SvcError;
use sea_orm::{Condition, DatabaseConnection};
use serde_json::json;
use std::collections::HashMap;
use std::time::Duration;
use validator::ValidationError;

/// 单次导出行数上限（低于 IEH 数据面 10 万行硬上限，留出响应体余量）。
pub const MAX_EXPORT_ROWS: u64 = 50_000;

const IEH_SVC_NAME: &str = "ieh-svr";
const APP_CODE: &str = "adm";
const IEH_TIMEOUT_SECS: u64 = 60;

#[derive(Debug, Clone, Copy)]
struct ExportColumn {
    key: &'static str,
    label: &'static str,
}

/// 可导出的审计日志种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogExportKind {
    OpLog,
    LoginLog,
    LoginFailLog,
    LockLog,
}

impl LogExportKind {
    pub fn urn(self) -> &'static str {
        match self {
            Self::OpLog => "POST:/adm/op-log/export",
            Self::LoginLog => "POST:/adm/login-log/export",
            Self::LoginFailLog => "POST:/adm/login-fail-log/export",
            Self::LockLog => "POST:/adm/lock-log/export",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::OpLog => "导出操作日志",
            Self::LoginLog => "导出登录日志",
            Self::LoginFailLog => "导出登录失败日志",
            Self::LockLog => "导出锁定日志",
        }
    }

    fn file_stem(self) -> &'static str {
        match self {
            Self::OpLog => "操作日志",
            Self::LoginLog => "登录日志",
            Self::LoginFailLog => "登录失败日志",
            Self::LockLog => "锁定日志",
        }
    }

    fn columns(self) -> &'static [ExportColumn] {
        match self {
            Self::OpLog => &[
                ExportColumn {
                    key: "createMs",
                    label: "操作时间",
                },
                ExportColumn {
                    key: "userId",
                    label: "用户",
                },
                ExportColumn {
                    key: "opTypeCode",
                    label: "类型",
                },
                ExportColumn {
                    key: "opTitle",
                    label: "操作",
                },
                ExportColumn {
                    key: "opUrn",
                    label: "访问路径",
                },
                ExportColumn {
                    key: "remark",
                    label: "备注",
                },
                ExportColumn {
                    key: "id",
                    label: "日志编号",
                },
            ],
            Self::LoginLog => &[
                ExportColumn {
                    key: "loginMs",
                    label: "登录时间",
                },
                ExportColumn {
                    key: "userId",
                    label: "用户",
                },
                ExportColumn {
                    key: "personId",
                    label: "人员",
                },
                ExportColumn {
                    key: "loginIp",
                    label: "登录 IP",
                },
                ExportColumn {
                    key: "deviceId",
                    label: "客户端 / 设备",
                },
                ExportColumn {
                    key: "duration",
                    label: "会话时长",
                },
                ExportColumn {
                    key: "logoutMs",
                    label: "登出时间",
                },
                ExportColumn {
                    key: "logoutReason",
                    label: "结束原因",
                },
                ExportColumn {
                    key: "id",
                    label: "日志编号",
                },
            ],
            Self::LoginFailLog => &[
                ExportColumn {
                    key: "loginMs",
                    label: "尝试时间",
                },
                ExportColumn {
                    key: "loginAccount",
                    label: "登录账号",
                },
                ExportColumn {
                    key: "userId",
                    label: "关联用户 / 人员",
                },
                ExportColumn {
                    key: "failReason",
                    label: "失败原因",
                },
                ExportColumn {
                    key: "failDetail",
                    label: "详情",
                },
                ExportColumn {
                    key: "loginIp",
                    label: "登录 IP",
                },
                ExportColumn {
                    key: "id",
                    label: "日志编号",
                },
            ],
            Self::LockLog => &[
                ExportColumn {
                    key: "lockMs",
                    label: "锁定时间",
                },
                ExportColumn {
                    key: "userId",
                    label: "用户",
                },
                ExportColumn {
                    key: "lockReason",
                    label: "锁定原因",
                },
                ExportColumn {
                    key: "unlockMs",
                    label: "解锁时间",
                },
                ExportColumn {
                    key: "unlockReason",
                    label: "解锁原因",
                },
                ExportColumn {
                    key: "id",
                    label: "日志编号",
                },
            ],
        }
    }
}

/// 导出结果：文件名、字节、内容类型、数据行数。
pub struct ExportedFile {
    pub file_name: String,
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub rows: usize,
}

fn invalid(message: impl Into<String>) -> SvcError {
    SvcError::Validation(ValidationError::new("export").with_message(message.into().into()))
}

fn format_ms(ms: i64) -> String {
    let Some(dt) = chrono::DateTime::from_timestamp_millis(ms) else {
        return ms.to_string();
    };
    let tz = FixedOffset::east_opt(8 * 3600).expect("UTC+8 固定偏移合法");
    dt.with_timezone(&tz)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

fn file_stamp() -> String {
    let tz = FixedOffset::east_opt(8 * 3600).expect("UTC+8 固定偏移合法");
    chrono::Utc::now()
        .with_timezone(&tz)
        .format("%Y%m%d-%H%M%S")
        .to_string()
}

fn logout_reason_label(value: &str) -> &str {
    match value {
        "logout" => "主动登出",
        "replaced" => "重复登录顶号",
        "timeout" => "空闲超时",
        "revoked" => "强制下线",
        "expired" => "令牌过期",
        "migration" => "历史归并",
        other => other,
    }
}

fn client_type_label(value: &str) -> &str {
    match value {
        "web" => "浏览器",
        "ios" => "iOS",
        "android" => "Android",
        "pc" => "桌面端",
        "other" => "其它",
        other => other,
    }
}

fn fail_reason_label(value: &str) -> &str {
    match value {
        "bad_credentials" => "账号或口令错误",
        "locked" => "账号锁定",
        "disabled" => "账号停用",
        "expired" => "账号过期",
        "ambiguous_account" => "账号标识不唯一",
        "invalid_request" => "参数校验失败",
        "invalid_json" => "请求内容无法解析",
        "internal_error" => "系统异常",
        "rejected" => "其他业务拒绝",
        other => other,
    }
}

fn duration_label(login_ms: i64, logout_ms: Option<i64>) -> String {
    let Some(logout_ms) = logout_ms else {
        return "未结束".to_string();
    };
    if logout_ms <= 0 {
        return "--".to_string();
    }
    let seconds = ((logout_ms - login_ms).max(0) + 500) / 1000;
    if seconds < 60 {
        format!("{seconds} 秒")
    } else {
        format!("{} 分 {} 秒", seconds / 60, seconds % 60)
    }
}

fn user_name(users: &HashMap<i64, String>, id: i64) -> String {
    users.get(&id).cloned().unwrap_or_else(|| format!("#{id}"))
}

struct Lookups {
    users: HashMap<i64, String>,
    user_person: HashMap<i64, Option<i64>>,
    user_code: HashMap<i64, Option<String>>,
    persons: HashMap<i64, String>,
    op_types: HashMap<String, String>,
}

impl Lookups {
    async fn load(db: &DatabaseConnection, kind: LogExportKind) -> Result<Self, SvcError> {
        let users = AdmUserDao::list_by_condition::<_, adm_user::Model>(
            Condition::all(),
            &Some("id:asc".to_string()),
            db,
        )
        .await?;
        let mut user_name_map = HashMap::with_capacity(users.len());
        let mut user_person_map = HashMap::with_capacity(users.len());
        let mut user_code_map = HashMap::with_capacity(users.len());
        for user in users {
            user_person_map.insert(user.id, user.person_id);
            user_code_map.insert(user.id, user.code);
            user_name_map.insert(user.id, user.name);
        }

        let mut person_map = HashMap::new();
        if matches!(kind, LogExportKind::LoginLog | LogExportKind::LoginFailLog) {
            let persons = AdmPersonDao::list_by_condition::<_, adm_person::Model>(
                Condition::all(),
                &Some("id:asc".to_string()),
                db,
            )
            .await?;
            for person in persons {
                person_map.insert(person.id, person.name);
            }
        }

        let mut op_type_map = HashMap::new();
        if kind == LogExportKind::OpLog {
            let op_types = AdmOpTypeDao::list_by_condition::<_, adm_op_type::Model>(
                Condition::all(),
                &Some("sort_order:asc".to_string()),
                db,
            )
            .await?;
            for item in op_types {
                op_type_map.insert(item.code, item.name);
            }
        }

        Ok(Self {
            users: user_name_map,
            user_person: user_person_map,
            user_code: user_code_map,
            persons: person_map,
            op_types: op_type_map,
        })
    }

    fn person_text(&self, user_id: Option<i64>) -> String {
        let Some(user_id) = user_id else {
            return "--".to_string();
        };
        let Some(Some(person_id)) = self.user_person.get(&user_id) else {
            return "--".to_string();
        };
        let name = match self.persons.get(person_id) {
            Some(name) => name.clone(),
            None => format!("#{person_id}"),
        };
        match self
            .user_code
            .get(&user_id)
            .and_then(|code| code.as_deref())
        {
            Some(code) if !code.is_empty() => format!("{name}（{code}）"),
            _ => name,
        }
    }

    fn fail_user_text(&self, user_id: Option<i64>) -> String {
        let Some(user_id) = user_id else {
            return "账号不存在或无法关联".to_string();
        };
        match self.users.get(&user_id) {
            Some(name) => {
                let person = self.person_text(Some(user_id));
                if person == "--" {
                    format!("{name} / 未关联人员")
                } else {
                    format!("{name} / {person}")
                }
            }
            None => "账号不存在或无法关联".to_string(),
        }
    }
}

fn resolve_columns<'a>(
    kind: LogExportKind,
    requested: &[String],
) -> Result<Vec<(&'static str, &'static str)>, SvcError> {
    let allowed = kind.columns();
    if requested.is_empty() {
        return Ok(allowed.iter().map(|col| (col.key, col.label)).collect());
    }
    let mut picked: Vec<(&'static str, &'static str)> = Vec::with_capacity(requested.len());
    let mut used = std::collections::HashSet::new();
    for key in requested {
        let key = key.trim();
        if key.is_empty() || !used.insert(key.to_string()) {
            continue;
        }
        let Some(column) = allowed.iter().find(|column| column.key == key) else {
            return Err(invalid(format!("不支持导出列：{key}")));
        };
        picked.push((column.key, column.label));
    }
    if picked.is_empty() {
        return Err(invalid("没有可导出的列"));
    }
    Ok(picked)
}

fn build_params(query: &HashMap<String, String>) -> SearchParams {
    let pairs = query
        .iter()
        .filter(|(key, value)| {
            !key.is_empty()
                && !value.is_empty()
                && key.as_str() != "_page"
                && key.as_str() != "_size"
        })
        .map(|(key, value)| (key.clone(), value.clone()));
    SearchParams::from_pairs(pairs).with_page(1, MAX_EXPORT_ROWS + 1)
}

async fn render_and_download(
    format: i16,
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
    file_name: &str,
    operator_id: u64,
) -> Result<(Vec<u8>, String), SvcError> {
    let instance = choose_instance(IEH_SVC_NAME, None, None, Duration::from_secs(30))
        .await
        .map_err(|error| SvcError::Runtime(anyhow::anyhow!("导出服务暂不可用：{error}")))?;
    let base = instance_base_url(&instance);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(IEH_TIMEOUT_SECS))
        .build()
        .map_err(|error| SvcError::Runtime(anyhow::anyhow!("初始化导出客户端失败：{error}")))?;
    let user_header = operator_id.to_string();

    let render_resp = client
        .post(format!("{base}/ieh/cap/export/render"))
        .header("X-User-Id", &user_header)
        .json(&json!({
            "appCode": APP_CODE,
            "format": format,
            "columns": columns,
            "rows": rows,
            "includeHeader": true,
            "fileName": file_name,
        }))
        .send()
        .await
        .map_err(|error| SvcError::Runtime(anyhow::anyhow!("导出渲染服务调用失败：{error}")))?;

    let render_status = render_resp.status();
    let render_text = render_resp
        .text()
        .await
        .map_err(|error| SvcError::Runtime(anyhow::anyhow!("读取导出渲染响应失败：{error}")))?;
    let payload: serde_json::Value = serde_json::from_str(&render_text).map_err(|_| {
        SvcError::Runtime(anyhow::anyhow!(
            "导出渲染服务返回异常（HTTP {render_status}）"
        ))
    })?;
    if !render_status.is_success()
        || payload.get("result").and_then(serde_json::Value::as_i64) != Some(1)
    {
        let message = payload
            .get("msg")
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.trim().is_empty())
            .unwrap_or("导出文件渲染失败，请稍后重试");
        return Err(SvcError::Runtime(anyhow::anyhow!("{message}")));
    }
    let file_id = payload
        .pointer("/extra/fileId")
        .and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|text| text.parse::<u64>().ok()))
        })
        .ok_or_else(|| SvcError::Runtime(anyhow::anyhow!("导出服务没有返回文件编号")))?;

    let download_resp = client
        .get(format!("{base}/ieh/cap/file/{file_id}/download"))
        .header("X-User-Id", &user_header)
        .send()
        .await
        .map_err(|error| SvcError::Runtime(anyhow::anyhow!("导出文件下载失败：{error}")))?;
    let download_status = download_resp.status();
    let content_type = download_resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let bytes = download_resp
        .bytes()
        .await
        .map_err(|error| SvcError::Runtime(anyhow::anyhow!("读取导出文件失败：{error}")))?
        .to_vec();
    if !download_status.is_success() {
        let message = serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|value| {
                value
                    .get("msg")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_else(|| format!("导出文件下载失败（HTTP {download_status}）"));
        return Err(SvcError::Runtime(anyhow::anyhow!("{message}")));
    }
    let content_type = content_type.unwrap_or_else(|| {
        if format == 0 {
            "text/csv; charset=utf-8".to_string()
        } else {
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string()
        }
    });
    Ok((bytes, content_type))
}

pub struct AdmExportSvc;

impl AdmExportSvc {
    /// 导出审计日志。
    pub async fn export_log(
        kind: LogExportKind,
        dto: AdmLogExportDto,
        operator_id: u64,
    ) -> Result<ExportedFile, SvcError> {
        export_log_inner(kind, dto, operator_id).await
    }

    /// 通用列表界面导出：只把界面已拿到的行交给 IEH 渲染，不再查业务库。
    ///
    /// 供其余业务前端共用：列表数据仍由各服务自己的查询接口按权限返回，
    /// adm 仅承担统一的导出渲染代理，避免每个服务复制 IEH 调用与权限适配。
    pub async fn render_ui_export(
        dto: AdmUiExportRenderDto,
        operator_id: u64,
    ) -> Result<ExportedFile, SvcError> {
        const MAX_COLUMNS: usize = 200;
        const MAX_CELL_CHARS: usize = 16_384;
        let format = match dto.format.trim().to_ascii_lowercase().as_str() {
            "csv" => 0_i16,
            "xlsx" => 1_i16,
            other => {
                return Err(invalid(format!(
                    "不支持的导出格式：{other}（仅支持 csv / xlsx）"
                )));
            }
        };
        if dto.columns.is_empty() {
            return Err(invalid("没有可导出的列"));
        }
        if dto.columns.len() > MAX_COLUMNS {
            return Err(invalid(format!("导出列过多（上限 {MAX_COLUMNS} 列）")));
        }
        let labels: Vec<String> = dto
            .columns
            .iter()
            .map(|label| label.trim().chars().take(120).collect::<String>())
            .collect();
        if labels.iter().any(|label| label.is_empty()) {
            return Err(invalid("导出列标题不能为空"));
        }
        if dto.rows.len() > usize::try_from(MAX_EXPORT_ROWS).unwrap_or(50_000) {
            return Err(invalid(format!(
                "导出行数 {} 超过上限 {}",
                dto.rows.len(),
                MAX_EXPORT_ROWS
            )));
        }
        let width = labels.len();
        for (row_index, row) in dto.rows.iter().enumerate() {
            if row.len() != width {
                return Err(invalid(format!(
                    "第 {} 行列数 {} 与列标题 {} 不一致",
                    row_index + 1,
                    row.len(),
                    width
                )));
            }
            for (col_index, cell) in row.iter().enumerate() {
                if cell.chars().count() > MAX_CELL_CHARS {
                    return Err(invalid(format!(
                        "第 {} 行第 {} 列内容过长（上限 {MAX_CELL_CHARS} 字符）",
                        row_index + 1,
                        col_index + 1
                    )));
                }
            }
        }
        let ext = if format == 0 { "csv" } else { "xlsx" };
        let raw_stem = dto
            .file_name
            .as_deref()
            .map(str::trim)
            .unwrap_or_default()
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default();
        let stem = raw_stem
            .strip_suffix(".csv")
            .or_else(|| raw_stem.strip_suffix(".xlsx"))
            .unwrap_or(raw_stem)
            .trim()
            .chars()
            .take(80)
            .collect::<String>();
        let stem = if stem.is_empty() {
            "导出数据".to_string()
        } else {
            stem
        };
        let file_name = format!("{stem}.{ext}");
        let data_rows = dto.rows.len();
        let (bytes, content_type) =
            render_and_download(format, labels, dto.rows, &file_name, operator_id).await?;
        Ok(ExportedFile {
            file_name,
            bytes,
            content_type,
            rows: data_rows,
        })
    }
}

async fn export_log_inner(
    kind: LogExportKind,
    dto: AdmLogExportDto,
    operator_id: u64,
) -> Result<ExportedFile, SvcError> {
    let format = match dto.format.trim().to_ascii_lowercase().as_str() {
        "csv" => 0_i16,
        "xlsx" => 1_i16,
        other => {
            return Err(invalid(format!(
                "不支持的导出格式：{other}（仅支持 csv / xlsx）"
            )));
        }
    };
    let columns = resolve_columns(kind, &dto.columns)?;
    let params = build_params(&dto.query);
    let db = robotech::db::get_db_conn()?;
    let lookups = Lookups::load(&db, kind).await?;

    let rows: Vec<Vec<String>> = match kind {
        LogExportKind::OpLog => {
            let (_, total, models) = AdmOpLogDao::search_page::<
                DatabaseConnection,
                adm_op_log::Model,
            >(&params, db.as_ref())
            .await?;
            check_total(total)?;
            models
                .into_iter()
                .map(|row| {
                    columns
                        .iter()
                        .map(|(key, _)| match *key {
                            "createMs" => format_ms(row.create_ms),
                            "userId" => user_name(&lookups.users, row.user_id),
                            "opTypeCode" => lookups
                                .op_types
                                .get(&row.op_type_code)
                                .cloned()
                                .unwrap_or_else(|| row.op_type_code.clone()),
                            "opTitle" => row.op_title.clone(),
                            "opUrn" => row.op_urn.clone(),
                            "remark" => row.remark.clone().unwrap_or_default(),
                            "id" => row.id.to_string(),
                            _ => String::new(),
                        })
                        .collect()
                })
                .collect()
        }
        LogExportKind::LoginLog => {
            let (_, total, models) = AdmLoginLogDao::search_page::<
                DatabaseConnection,
                adm_login_log::Model,
            >(&params, db.as_ref())
            .await?;
            check_total(total)?;
            models
                .into_iter()
                .map(|row| {
                    columns
                        .iter()
                        .map(|(key, _)| match *key {
                            "loginMs" => format_ms(row.login_ms),
                            "userId" => row
                                .user_id
                                .map(|id| user_name(&lookups.users, id))
                                .unwrap_or_else(|| "--".to_string()),
                            "personId" => lookups.person_text(row.user_id),
                            "loginIp" => row.login_ip.clone(),
                            "deviceId" => {
                                let mut parts = Vec::new();
                                if let Some(client) = row.client_type.as_deref() {
                                    if !client.is_empty() {
                                        parts.push(client_type_label(client).to_string());
                                    }
                                }
                                if let Some(device) = row.device_id {
                                    parts.push(format!("#{device}"));
                                }
                                if parts.is_empty() {
                                    "浏览器".to_string()
                                } else {
                                    parts.join(" ")
                                }
                            }
                            "duration" => duration_label(row.login_ms, row.logout_ms),
                            "logoutMs" => row.logout_ms.map(format_ms).unwrap_or_default(),
                            "logoutReason" => row
                                .logout_reason
                                .as_deref()
                                .map(logout_reason_label)
                                .unwrap_or_default()
                                .to_string(),
                            "id" => row.id.to_string(),
                            _ => String::new(),
                        })
                        .collect()
                })
                .collect()
        }
        LogExportKind::LoginFailLog => {
            let (_, total, models) = AdmLoginFailLogDao::search_page::<
                DatabaseConnection,
                adm_login_fail_log::Model,
            >(&params, db.as_ref())
            .await?;
            check_total(total)?;
            models
                .into_iter()
                .map(|row| {
                    columns
                        .iter()
                        .map(|(key, _)| match *key {
                            "loginMs" => format_ms(row.login_ms),
                            "loginAccount" => row.login_account.clone(),
                            "userId" => lookups.fail_user_text(row.user_id),
                            "failReason" => fail_reason_label(&row.fail_reason).to_string(),
                            "failDetail" => row.fail_detail.clone().unwrap_or_default(),
                            "loginIp" => row.login_ip.clone(),
                            "id" => row.id.to_string(),
                            _ => String::new(),
                        })
                        .collect()
                })
                .collect()
        }
        LogExportKind::LockLog => {
            let (_, total, models) = AdmLockLogDao::search_page::<
                DatabaseConnection,
                adm_lock_log::Model,
            >(&params, db.as_ref())
            .await?;
            check_total(total)?;
            models
                .into_iter()
                .map(|row| {
                    columns
                        .iter()
                        .map(|(key, _)| match *key {
                            "lockMs" => format_ms(row.lock_ms),
                            "userId" => row
                                .user_id
                                .map(|id| user_name(&lookups.users, id))
                                .unwrap_or_else(|| "--".to_string()),
                            "lockReason" => row.lock_reason.clone(),
                            "unlockMs" => row.unlock_ms.map(format_ms).unwrap_or_default(),
                            "unlockReason" => row.unlock_reason.clone().unwrap_or_default(),
                            "id" => row.id.to_string(),
                            _ => String::new(),
                        })
                        .collect()
                })
                .collect()
        }
    };

    let data_rows = rows.len();
    let ext = if format == 0 { "csv" } else { "xlsx" };
    let file_name = format!("{}-{}.{}", kind.file_stem(), file_stamp(), ext);
    let labels = columns
        .iter()
        .map(|(_, label)| (*label).to_string())
        .collect();
    let (bytes, content_type) =
        render_and_download(format, labels, rows, &file_name, operator_id).await?;

    Ok(ExportedFile {
        file_name,
        bytes,
        content_type,
        rows: data_rows,
    })
}

fn check_total(total: robotech::api::U64) -> Result<(), SvcError> {
    if total.value() > MAX_EXPORT_ROWS {
        return Err(invalid(format!(
            "当前筛选结果共 {} 行，超过单次导出上限 {MAX_EXPORT_ROWS} 行，请缩小筛选范围后再导出",
            total.value()
        )));
    }
    Ok(())
}
