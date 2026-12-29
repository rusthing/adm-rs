//! # 通用列表导入代理服务
//!
//! 列表工具栏「导入」的唯一后端出口，链路固定为：
//! 1. 浏览器 → adm：模板生成 / 源文件上传 / 解析预览 / 发起导入 / 查结果 / 下载行级错误；
//! 2. adm 以操作者身份调用 IEH 数据面导入能力（`/ieh/cap/import/*`）：IEH 负责文件解析、
//!    列映射、类型转换与行级校验，并把通过校验的行按批回调 `callbackUrl`；
//! 3. IEH → `POST /adm/import/callback/{token}`：回调不带登录态，凭 Redis 里的
//!    `token → { 操作者, 目标服务, 新增接口 }` 上下文找回「谁在导、导到哪」，再逐行转发到
//!    目标服务**既有的新增接口**（带原操作者的 `X-User-Id`，沿用接口原有的校验与审计）；
//! 4. adm 把逐行结果按 IEH 的回调应答格式（裸 JSON `{"errors":[...]}`，不裹 `Ro`）返回，
//!    IEH 据此记成功/失败行，前端 `run/{id}` 轮询状态、`errors/download` 取失败明细。
//!
//! 约定：
//! - 浏览器不直连 IEH 能力面，也不需要 IEH 权限；
//! - 发起导入前先核 `POST {addPath}`：必须登记在 `adm_route_registry`、且当前账号按权限点
//!   总表判定通过（`Uncontrolled` 或 `Allowed`），否则直接拒绝；
//! - 回调里的 `{token}` 是 32 位十六进制随机串，上下文 TTL 6 小时；过期或缺失时整批按
//!   行级失败应答（IEH 不会整批重试，避免重复写库）；
//! - 一批必须在 IEH 回调时限（默认 10 秒）内应答：单行转发限时 [`ROW_TIMEOUT_SECS`] 秒、
//!   最多 [`CALLBACK_CONCURRENCY`] 路并发，超出 [`CALLBACK_BUDGET_SECS`] 预算仍未转发的行
//!   直接按失败应答（「导入处理超时」），防止整批超时触发重试造成重复新增。

use crate::dto::{AdmImportPreviewDto, AdmImportRunDto, AdmImportTemplateDto};
use crate::mo::adm_route_registry;
use crate::svc::{AuthzDecision, current_scope, decide, load_perm_ids};
use crate::utils::perm_registry;
use crate::vo::{
    AdmImportPreviewVo, AdmImportRunStatusVo, AdmImportRunVo, AdmImportTemplateVo,
    AdmImportUploadVo,
};
use robotech::api::U64;
use robotech::dao::DaoError;
use robotech::db::get_db_conn;
use robotech::micro_svc::{choose_instance, instance_base_url};
use robotech::svc::SvcError;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use utoipa::ToSchema;
use validator::ValidationError;

/// IEH 服务注册名。
const IEH_SVC_NAME: &str = "ieh-svr";
/// adm 自己在注册中心的实例名（拼回调地址用）。
const SELF_SVC_NAME: &str = "adm-rs-svr";
/// 归属应用编码（IEH 文件台账、导入执行记录都挂在这个应用下）。
const APP_CODE: &str = "adm";
/// 调 IEH 能力面的超时（秒）。
const IEH_TIMEOUT_SECS: u64 = 30;
/// 服务发现选实例的超时（秒）。
const CHOOSE_TIMEOUT_SECS: u64 = 30;
/// 转发单行到目标新增接口的超时（秒）。
const ROW_TIMEOUT_SECS: u64 = 3;
/// 回调转发时的并发路数。
const CALLBACK_CONCURRENCY: usize = 8;
/// 单批回调转发的总预算（秒）；必须明显小于 IEH 的回调时限（默认 10 秒）。
const CALLBACK_BUDGET_SECS: u64 = 7;
/// 回调单批行数缺省值。
const DEFAULT_BATCH_SIZE: i32 = 20;
/// 回调单批行数上限。
pub const MAX_BATCH_SIZE: i32 = 100;
/// 列映射最多列数。
const MAX_COLUMNS: usize = 100;
/// 列映射 JSON 长度上限（字符）。
const MAX_COLUMN_JSON_CHARS: usize = 32 * 1024;
/// 上传源文件大小上限（字节）。
pub const MAX_UPLOAD_BYTES: usize = 32 * 1024 * 1024;
/// 导入回调上下文在 Redis 里的键前缀。
const CTX_KEY_PREFIX: &str = "adm:import:ctx:";
/// 回调上下文有效期（秒）：6 小时。
const CTX_TTL_SECS: u64 = 6 * 3600;

/// 可接收导入落库的目标服务。
#[derive(Debug, Clone, Copy)]
struct TargetService {
    /// 服务代号，也是网关路由前缀（如 `alarm` → `/alarm/...`）。
    code: &'static str,
    /// 接口路径前缀（含前导 `/`）。
    prefix: &'static str,
    /// 路由注册表 / 权限点总表里的服务码（各仓 `data/meta.jsonl` 的 `svc`）。
    svc_code: &'static str,
    /// 注册中心里的实例服务名（`choose_instance` 用）。
    consul_name: &'static str,
}

/// 目标服务白名单：服务代号 → 路由前缀 / 注册表服务码 / 注册中心实例名。
///
/// 三个名字并不总是一样（`dtw` 的注册表服务码是 `dtw-svr`、实例名却是 `dtw-rs-svr`），
/// 所以并排写死在一张表里，禁止从字符串猜。
const TARGET_SERVICES: &[TargetService] = &[
    TargetService {
        code: "adm",
        prefix: "/adm",
        svc_code: "adm-svr",
        consul_name: "adm-rs-svr",
    },
    TargetService {
        code: "alarm",
        prefix: "/alarm",
        svc_code: "alarm-svr",
        consul_name: "alarm-svr",
    },
    TargetService {
        code: "dbz",
        prefix: "/dbz",
        svc_code: "dbz-svr",
        consul_name: "dbz-svr",
    },
    TargetService {
        code: "dcc",
        prefix: "/dcc",
        svc_code: "dcc-svr",
        consul_name: "dcc-svr",
    },
    TargetService {
        code: "dtw",
        prefix: "/dtw",
        svc_code: "dtw-svr",
        consul_name: "dtw-rs-svr",
    },
    TargetService {
        code: "ieh",
        prefix: "/ieh",
        svc_code: "ieh-svr",
        consul_name: "ieh-svr",
    },
    TargetService {
        code: "jobx",
        prefix: "/jobx",
        svc_code: "jobx-svr",
        consul_name: "jobx-svr",
    },
    TargetService {
        code: "msg",
        prefix: "/msg",
        svc_code: "msg-svr",
        consul_name: "msg-rs-svr",
    },
    TargetService {
        code: "oss",
        prefix: "/oss",
        svc_code: "oss-svr",
        consul_name: "oss-rs-svr",
    },
    TargetService {
        code: "pong",
        prefix: "/pong",
        svc_code: "pong-svr",
        consul_name: "pong-svr",
    },
    TargetService {
        code: "smw",
        prefix: "/smw",
        svc_code: "smw-svr",
        consul_name: "smw-svr",
    },
    TargetService {
        code: "syn",
        prefix: "/syn",
        svc_code: "syn-svr",
        consul_name: "syn-svr",
    },
    TargetService {
        code: "uiam",
        prefix: "/uiam",
        svc_code: "uiam-svr",
        consul_name: "uiam-svr",
    },
];

/// 回调上下文：谁（操作者）在导、导到哪个服务的哪个新增接口。
///
/// 存 Redis（JSON），回调 URL 里只带随机 token，不暴露用户与接口信息。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportCtx {
    /// 操作者用户 ID（转发时作为 `X-User-Id`）
    user_id: u64,
    /// 目标服务代号（[`TargetService::code`]）
    service: String,
    /// 目标新增接口路径
    add_path: String,
    /// IEH 执行记录 ID（发起后回写；回调早于回写时为空，不做校验）
    #[serde(default)]
    run_id: Option<u64>,
}

/// IEH 批量回调体（对齐 `IehCapCallbackBatchDto`）。
///
/// IEH 把 `values` 的键按列映射的 `target`（业务字段名）写好，值按 `kind` 转好类型；
/// adm 只做转发，不再解析行值。
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportCallbackBatch {
    /// IEH 执行记录 ID
    pub run_id: u64,
    /// 归属应用编码
    #[serde(default)]
    pub app_code: String,
    /// 幂等业务键（原样带回）
    #[serde(default)]
    pub biz_key: Option<String>,
    /// 批次序号（从 1 开始）
    #[serde(default)]
    pub batch_no: u32,
    /// 通过校验的行
    #[serde(default)]
    pub rows: Vec<ImportCallbackRow>,
}

/// 回调批次里的一行。
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportCallbackRow {
    /// 文件数据行号（1 开始，不含表头）
    pub row_no: i64,
    /// 业务字段名 → 值
    #[serde(default)]
    pub values: Map<String, Value>,
}

/// 对一批行的应答（对齐 IEH `IehCapCallbackAckDto`，裸 JSON 不裹 `Ro`）。
#[derive(Debug, Clone, Default, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportCallbackAck {
    /// 被拒绝的行；空数组表示整批通过
    pub errors: Vec<ImportCallbackRowError>,
}

/// 被拒绝的一行。
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportCallbackRowError {
    /// 文件数据行号
    pub row_no: i64,
    /// 相关列（本通道不定位列，恒不输出）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_name: Option<String>,
    /// 拒绝原因
    pub message: String,
}

/// 下载到的行级错误文件。
#[derive(Debug, Clone)]
pub struct ImportErrorsFile {
    /// 文件字节
    pub bytes: Vec<u8>,
    /// 媒体类型
    pub content_type: String,
    /// 建议文件名
    pub file_name: String,
}

/// # 通用列表导入代理服务
pub struct AdmImportSvc;

impl AdmImportSvc {
    /// # 生成导入模板（委托 IEH 按列定义写表头文件）
    pub async fn template(
        dto: AdmImportTemplateDto,
        operator_id: u64,
    ) -> Result<AdmImportTemplateVo, SvcError> {
        validate_column_json(&dto.column_json)?;
        let format = parse_format(dto.format.as_deref().unwrap_or("xlsx"))?;
        let payload = json!({
            "format": format,
            "columnJson": dto.column_json.trim(),
            "sheetName": dto.sheet_name,
            "headerRow": dto.header_row,
        });
        let extra = ieh_post_json("/ieh/cap/import/template", &payload, operator_id).await?;
        serde_json::from_value(extra)
            .map_err(|error| runtime(format!("导入模板结果解析失败：{error}")))
    }

    /// # 上传导入源文件（转存到 IEH 文件台账，归属应用 `adm`）
    pub async fn upload(
        file_name: &str,
        bytes: Vec<u8>,
        operator_id: u64,
    ) -> Result<AdmImportUploadVo, SvcError> {
        let name = file_name.trim();
        if name.is_empty() {
            return Err(invalid("上传文件名不能为空"));
        }
        if bytes.is_empty() {
            return Err(invalid("上传文件为空"));
        }
        if bytes.len() > MAX_UPLOAD_BYTES {
            return Err(invalid(format!(
                "上传文件不能超过 {}MB",
                MAX_UPLOAD_BYTES / 1024 / 1024
            )));
        }
        let (base, client) = ieh_client().await?;
        let form = reqwest::multipart::Form::new().part(
            "file",
            reqwest::multipart::Part::bytes(bytes).file_name(name.to_string()),
        );
        let response = client
            .post(format!("{base}/ieh/file/upload/0"))
            .header("X-User-Id", operator_id.to_string())
            .header("X-App-Code", APP_CODE)
            .multipart(form)
            .send()
            .await
            .map_err(|error| runtime(format!("导入文件上传失败：{error}")))?;
        let extra = read_ieh_payload(response).await?;
        let file: IehFileBrief = serde_json::from_value(extra)
            .map_err(|error| runtime(format!("导入文件上传结果解析失败：{error}")))?;
        Ok(AdmImportUploadVo {
            file_id: file.id,
            name: file.name,
            size: U64(file.size.max(0) as u64),
        })
    }

    /// # 导入预览（IEH 解析文件 + 列映射校验，不写库）
    pub async fn preview(
        dto: AdmImportPreviewDto,
        operator_id: u64,
    ) -> Result<AdmImportPreviewVo, SvcError> {
        validate_column_json(&dto.column_json)?;
        let format = parse_format(&dto.format)?;
        let payload = json!({
            "appCode": APP_CODE,
            "fileId": dto.file_id,
            "format": format,
            "sheetName": dto.sheet_name,
            "headerRow": dto.header_row,
            "dataStartRow": dto.data_start_row,
            "encoding": dto.encoding,
            "delimiter": dto.delimiter,
            "columnJson": dto.column_json.trim(),
            "sampleRows": dto.sample_rows,
        });
        let extra = ieh_post_json("/ieh/cap/import/preview", &payload, operator_id).await?;
        let mut vo: AdmImportPreviewVo = serde_json::from_value(extra)
            .map_err(|error| runtime(format!("导入预览结果解析失败：{error}")))?;
        if vo.total_rows.0 == 0 {
            vo.total_rows = U64(vo.rows.len() as u64);
        }
        Ok(vo)
    }

    /// # 发起导入
    ///
    /// 先做本端校验（列映射、格式、目标服务白名单、目标接口登记与权限），再把文件交给
    /// IEH 执行；通过校验的行由 IEH 回调 [`callback`] 转发到目标新增接口。
    pub async fn run(dto: AdmImportRunDto, operator_id: u64) -> Result<AdmImportRunVo, SvcError> {
        validate_column_json(&dto.column_json)?;
        let format = parse_format(&dto.format)?;
        let target = resolve_target(&dto.target.service)?;
        let add_path = normalize_target_path(target, &dto.target.add_path)?;
        let batch_size = match dto.batch_size {
            None => DEFAULT_BATCH_SIZE,
            Some(size) if (1..=MAX_BATCH_SIZE).contains(&size) => size,
            Some(size) => {
                return Err(invalid(format!(
                    "每批行数需在 1..={MAX_BATCH_SIZE} 之间（收到 {size}）"
                )));
            }
        };
        verify_target_route(target, &add_path).await?;
        ensure_target_permission(&add_path).await?;

        // 先把上下文落 Redis，再发起执行：IEH 一旦开跑就可能立刻回调。
        let token = random_token();
        let callback_url = build_callback_url(&token).await?;
        let mut ctx = ImportCtx {
            user_id: operator_id,
            service: target.code.to_string(),
            add_path: add_path.clone(),
            run_id: None,
        };
        save_ctx(&token, &ctx).await?;

        let mut payload = json!({
            "appCode": APP_CODE,
            "fileId": dto.file_id,
            "format": format,
            "columnJson": dto.column_json.trim(),
            "sheetName": dto.sheet_name,
            "headerRow": dto.header_row,
            "dataStartRow": dto.data_start_row,
            "encoding": dto.encoding,
            "delimiter": dto.delimiter,
            "callbackUrl": callback_url,
            "batchSize": batch_size,
        });
        if let Some(biz_key) = dto
            .biz_key
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            payload["bizKey"] = Value::String(biz_key.to_string());
        }
        let extra = match ieh_post_json("/ieh/cap/import/run", &payload, operator_id).await {
            Ok(extra) => extra,
            Err(error) => {
                delete_ctx(&token).await;
                return Err(error);
            }
        };
        // IEH 的 VO 无符号整数字段按框架约定序列化成字符串，这里数字与字符串都接受。
        let run_id = extra
            .get("id")
            .and_then(json_u64_loose)
            .ok_or_else(|| runtime("导入服务没有返回执行编号"))?;
        ctx.run_id = Some(run_id);
        // 回写执行编号；失败不影响回调（token 已经可用，回调不强制校验 runId）。
        let _ = save_ctx(&token, &ctx).await;
        Ok(AdmImportRunVo {
            run_id: U64(run_id),
        })
    }

    /// # 查导入执行状态（委托 IEH 执行记录）
    pub async fn run_status(
        run_id: u64,
        operator_id: u64,
    ) -> Result<AdmImportRunStatusVo, SvcError> {
        let extra = ieh_get_json(&format!("/ieh/cap/run/{run_id}"), operator_id).await?;
        serde_json::from_value(extra)
            .map_err(|error| runtime(format!("导入执行状态解析失败：{error}")))
    }

    /// # 下载行级错误报告（UTF-8 CSV，委托 IEH 生成）
    pub async fn download_errors(
        run_id: u64,
        operator_id: u64,
    ) -> Result<ImportErrorsFile, SvcError> {
        let (base, client) = ieh_client().await?;
        let response = client
            .get(format!("{base}/ieh/cap/run/{run_id}/errors/download"))
            .header("X-User-Id", operator_id.to_string())
            .send()
            .await
            .map_err(|error| runtime(format!("下载导入错误报告失败：{error}")))?;
        let status = response.status();
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let bytes = response
            .bytes()
            .await
            .map_err(|error| runtime(format!("读取导入错误报告失败：{error}")))?
            .to_vec();
        if !status.is_success() {
            let message = serde_json::from_slice::<Value>(&bytes)
                .ok()
                .and_then(|value| value.get("msg").and_then(Value::as_str).map(str::to_string))
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| format!("下载导入错误报告失败（HTTP {status}）"));
            return Err(runtime(message));
        }
        Ok(ImportErrorsFile {
            bytes,
            content_type: content_type.unwrap_or_else(|| "text/csv; charset=utf-8".to_string()),
            file_name: format!("导入错误_{run_id}.csv"),
        })
    }

    /// # IEH 导入回调入口（无登录态，凭 URL 里的 token 鉴权）
    ///
    /// 逐行把 `values` POST 到上下文里的目标新增接口：HTTP 2xx 且 `result == 1` 算成功，
    /// 否则该行进 `errors`（原因取接口返回的 `msg`）。任何失败都转成**行级错误**应答，
    /// 让 IEH 记失败行而不是整批重试。
    pub async fn callback(token: &str, batch: ImportCallbackBatch) -> ImportCallbackAck {
        let ctx = match load_ctx(token).await {
            Ok(Some(ctx)) => ctx,
            Ok(None) => return reject_all(&batch.rows, "导入会话已失效或不存在，请重新发起导入"),
            Err(error) => {
                let message = format!("读取导入上下文失败：{error}");
                return reject_all(&batch.rows, &message);
            }
        };
        if let Some(expected) = ctx.run_id {
            if expected != batch.run_id {
                return reject_all(&batch.rows, "导入批次与执行记录不匹配");
            }
        }
        dispatch_rows(&ctx, &batch.rows).await
    }
}

/// # 逐行转发到目标新增接口
async fn dispatch_rows(ctx: &ImportCtx, rows: &[ImportCallbackRow]) -> ImportCallbackAck {
    if rows.is_empty() {
        return ImportCallbackAck::default();
    }
    let Ok(target) = resolve_target(&ctx.service) else {
        return reject_all(rows, "导入目标服务不受支持");
    };
    let instance =
        match choose_instance(target.consul_name, None, None, Duration::from_secs(10)).await {
            Ok(instance) => instance,
            Err(error) => return reject_all(rows, &format!("目标服务暂不可用：{error}")),
        };
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(ROW_TIMEOUT_SECS))
        .build()
    {
        Ok(client) => client,
        Err(error) => return reject_all(rows, &format!("初始化导入转发客户端失败：{error}")),
    };
    let url = format!("{}{}", instance_base_url(&instance), ctx.add_path);
    let user_id = ctx.user_id.to_string();
    let budget = Duration::from_secs(CALLBACK_BUDGET_SECS);
    let started = Instant::now();
    let mut errors: Vec<ImportCallbackRowError> = Vec::new();
    let mut cursor = 0usize;
    while cursor < rows.len() {
        if started.elapsed() > budget {
            for row in &rows[cursor..] {
                errors.push(row_error(row.row_no, "导入处理超时，本行未写入"));
            }
            break;
        }
        let end = (cursor + CALLBACK_CONCURRENCY).min(rows.len());
        let mut tasks = tokio::task::JoinSet::new();
        for row in &rows[cursor..end] {
            let client = client.clone();
            let url = url.clone();
            let user_id = user_id.clone();
            let row_no = row.row_no;
            let body = Value::Object(row.values.clone());
            tasks.spawn(async move {
                let outcome = post_add_row(&client, &url, &user_id, &body).await;
                (row_no, outcome)
            });
        }
        let mut outcomes: HashMap<i64, Result<(), String>> = HashMap::new();
        while let Some(joined) = tasks.join_next().await {
            if let Ok((row_no, outcome)) = joined {
                outcomes.insert(row_no, outcome);
            }
        }
        for row in &rows[cursor..end] {
            match outcomes.remove(&row.row_no) {
                Some(Ok(())) => {}
                Some(Err(message)) => errors.push(row_error(row.row_no, &message)),
                None => errors.push(row_error(row.row_no, "导入转发内部异常，本行未确认写入")),
            }
        }
        cursor = end;
    }
    ImportCallbackAck { errors }
}

/// 单行转发：POST JSON 到目标新增接口，按 `Ro` 口径判定成败。
async fn post_add_row(
    client: &reqwest::Client,
    url: &str,
    user_id: &str,
    body: &Value,
) -> Result<(), String> {
    let response = client
        .post(url)
        .header("X-User-Id", user_id)
        .json(body)
        .send()
        .await
        .map_err(|error| format!("调用新增接口失败：{error}"))?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    let Some(payload) = serde_json::from_str::<Value>(&text).ok() else {
        return Err(format!("新增接口返回异常（HTTP {status}）"));
    };
    if status.is_success() && payload.get("result").and_then(Value::as_i64) == Some(1) {
        return Ok(());
    }
    let message = payload
        .get("msg")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("新增失败（HTTP {status}）"));
    Err(message)
}

fn row_error(row_no: i64, message: &str) -> ImportCallbackRowError {
    ImportCallbackRowError {
        row_no,
        column_name: None,
        message: message.to_string(),
    }
}

fn reject_all(rows: &[ImportCallbackRow], message: &str) -> ImportCallbackAck {
    ImportCallbackAck {
        errors: rows
            .iter()
            .map(|row| row_error(row.row_no, message))
            .collect(),
    }
}

/// 校验列映射 JSON：必须是非空数组、不超过 100 列、每列 `source`/`target` 非空、
/// `target` 不重复、`kind`（若给）在 0..=4。
fn validate_column_json(raw: &str) -> Result<(), SvcError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(invalid("列映射不能为空"));
    }
    if trimmed.chars().count() > MAX_COLUMN_JSON_CHARS {
        return Err(invalid("列映射过长"));
    }
    let items: Vec<ColumnMappingItem> =
        serde_json::from_str(trimmed).map_err(|_| invalid("列映射不是合法的 JSON 数组"))?;
    if items.is_empty() {
        return Err(invalid("列映射至少要有一列"));
    }
    if items.len() > MAX_COLUMNS {
        return Err(invalid(format!("列映射不能超过 {MAX_COLUMNS} 列")));
    }
    let mut targets = HashSet::new();
    for (index, item) in items.iter().enumerate() {
        let no = index + 1;
        let source = item.source.trim();
        let target = item.target.trim();
        if source.is_empty() {
            return Err(invalid(format!("第 {no} 列缺少文件表头名（source）")));
        }
        if target.is_empty() {
            return Err(invalid(format!("第 {no} 列缺少业务字段名（target）")));
        }
        if !is_field_name(target) {
            return Err(invalid(format!("第 {no} 列的业务字段名不合法：{target}")));
        }
        if let Some(kind) = item.kind {
            if !(0..=4).contains(&kind) {
                return Err(invalid(format!(
                    "第 {no} 列的字段类型不合法（kind={kind}）"
                )));
            }
        }
        if !targets.insert(target.to_string()) {
            return Err(invalid(format!("列映射里业务字段重复：{target}")));
        }
    }
    Ok(())
}

/// 列映射项的最小校验视图（与 IEH `ColumnMapping` 同构，只解析校验用到的字段）。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ColumnMappingItem {
    #[serde(default)]
    source: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    kind: Option<i16>,
}

/// 业务字段名：ASCII 字母开头，只含字母数字下划线（camelCase 字段名）。
fn is_field_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_alphabetic() && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

/// 上传返回里用到的 IEH 文件台账字段。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IehFileBrief {
    id: U64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    size: i64,
}

/// 解析 `format`：`csv` → 0，`xlsx` → 1；也接受直接给整数编码。
/// 解析 IEH 响应里的无符号整数：框架把 u64 序列化成字符串，也兼容数字。
fn json_u64_loose(value: &Value) -> Option<u64> {
    match value {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn parse_format(text: &str) -> Result<i16, SvcError> {
    match text.trim().to_ascii_lowercase().as_str() {
        "csv" | "0" => Ok(0),
        "xlsx" | "1" => Ok(1),
        other => Err(invalid(format!(
            "不支持的导入文件格式：{other}（只支持 csv / xlsx）"
        ))),
    }
}

/// 按服务代号 / 路由注册表服务码 / 注册中心实例名解析目标服务。
fn resolve_target(service: &str) -> Result<&'static TargetService, SvcError> {
    let key = service.trim();
    TARGET_SERVICES
        .iter()
        .find(|item| {
            item.code.eq_ignore_ascii_case(key)
                || item.svc_code.eq_ignore_ascii_case(key)
                || item.consul_name.eq_ignore_ascii_case(key)
        })
        .ok_or_else(|| invalid(format!("不支持导入到该服务：{service}")))
}

/// 归一化并校验目标新增接口路径：必须落在该服务的路由前缀下，且是具体字面量路径
/// （不含参数占位、查询串、路径穿越）。
fn normalize_target_path(target: &TargetService, add_path: &str) -> Result<String, SvcError> {
    let path = add_path.trim().trim_end_matches('/').to_string();
    let prefix = format!("{}/", target.prefix);
    if !path.starts_with(&prefix) || path.len() <= prefix.len() {
        return Err(invalid(format!(
            "导入目标接口必须以 {prefix} 开头：{add_path}"
        )));
    }
    let rest = &path[prefix.len()..];
    let valid = rest
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '/' | '-' | '_'))
        && !rest.contains("//");
    if !valid {
        return Err(invalid(format!("导入目标接口路径不合法：{add_path}")));
    }
    Ok(path)
}

/// 目标新增接口必须登记在 `adm_route_registry`（POST + 该服务 + 原始模板全等），
/// 且没被标成 `deny`。
async fn verify_target_route(target: &TargetService, add_path: &str) -> Result<(), SvcError> {
    let db = get_db_conn()?;
    let row = adm_route_registry::Entity::find()
        .filter(adm_route_registry::Column::Method.eq("POST"))
        .filter(adm_route_registry::Column::SvcCode.eq(target.svc_code))
        .filter(adm_route_registry::Column::PathTemplate.eq(add_path))
        .one(db.as_ref())
        .await
        .map_err(DaoError::parse_db_err)?;
    let Some(row) = row else {
        return Err(invalid(format!("目标接口不存在或未登记：POST {add_path}")));
    };
    if row.access_policy == "deny" {
        return Err(invalid(format!("目标接口已禁用：POST {add_path}")));
    }
    Ok(())
}

/// 按权限点总表核对当前账号是否有目标新增接口的权限（与 `require_auth` 同口径）。
async fn ensure_target_permission(add_path: &str) -> Result<(), SvcError> {
    let Some(scope) = current_scope() else {
        return Ok(());
    };
    let Some(registry) = perm_registry() else {
        return Ok(());
    };
    let urn = format!("POST:{add_path}");
    let perm_ids = load_perm_ids(&registry, &scope.role_ids).await?;
    if let AuthzDecision::Denied(perm) = decide(&registry, &perm_ids, &urn) {
        return Err(invalid(format!(
            "当前账号没有导入权限（{}）",
            perm.action_label()
        )));
    }
    Ok(())
}

/// 生成 32 位十六进制随机 token（16 字节熵）。
fn random_token() -> String {
    use rand::Rng;
    let mut rng = rand::rng();
    (0..32)
        .map(|_| char::from_digit(rng.random_range(0..16), 16).unwrap_or('0'))
        .collect()
}

fn ctx_key(token: &str) -> String {
    format!("{CTX_KEY_PREFIX}{token}")
}

/// 拼回调地址：`{本服务实例基址}/adm/import/callback/{token}`。
async fn build_callback_url(token: &str) -> Result<String, SvcError> {
    let instance = choose_instance(
        SELF_SVC_NAME,
        None,
        None,
        Duration::from_secs(CHOOSE_TIMEOUT_SECS),
    )
    .await
    .map_err(|error| runtime(format!("导入回调地址解析失败：{error}")))?;
    Ok(format!(
        "{}/adm/import/callback/{token}",
        instance_base_url(&instance)
    ))
}

async fn save_ctx(token: &str, ctx: &ImportCtx) -> Result<(), SvcError> {
    let text = serde_json::to_string(ctx)
        .map_err(|error| runtime(format!("序列化导入上下文失败：{error}")))?;
    let mut conn = robotech::redis::get_redis_conn()
        .map_err(|_| runtime("导入上下文存储不可用，无法发起导入"))?;
    let reply: redis::RedisResult<String> = redis::cmd("SET")
        .arg(ctx_key(token))
        .arg(text)
        .arg("EX")
        .arg(CTX_TTL_SECS)
        .query_async(&mut conn)
        .await;
    reply.map_err(|error| runtime(format!("保存导入上下文失败：{error}")))?;
    Ok(())
}

async fn load_ctx(token: &str) -> Result<Option<ImportCtx>, SvcError> {
    let mut conn =
        robotech::redis::get_redis_conn().map_err(|_| runtime("导入上下文存储不可用"))?;
    let reply: redis::RedisResult<Option<String>> = redis::cmd("GET")
        .arg(ctx_key(token))
        .query_async(&mut conn)
        .await;
    let text = reply.map_err(|error| runtime(format!("读取导入上下文失败：{error}")))?;
    match text {
        None => Ok(None),
        Some(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|error| runtime(format!("解析导入上下文失败：{error}"))),
    }
}

/// 发起失败时尽力清理上下文（清理失败不影响主错误返回）。
async fn delete_ctx(token: &str) {
    if let Ok(mut conn) = robotech::redis::get_redis_conn() {
        let _: redis::RedisResult<i64> = redis::cmd("DEL")
            .arg(ctx_key(token))
            .query_async(&mut conn)
            .await;
    }
}

async fn ieh_client() -> Result<(String, reqwest::Client), SvcError> {
    let instance = choose_instance(
        IEH_SVC_NAME,
        None,
        None,
        Duration::from_secs(CHOOSE_TIMEOUT_SECS),
    )
    .await
    .map_err(|error| runtime(format!("导入服务暂不可用：{error}")))?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(IEH_TIMEOUT_SECS))
        .build()
        .map_err(|error| runtime(format!("初始化导入客户端失败：{error}")))?;
    Ok((instance_base_url(&instance), client))
}

async fn ieh_post_json(path: &str, payload: &Value, operator_id: u64) -> Result<Value, SvcError> {
    let (base, client) = ieh_client().await?;
    let response = client
        .post(format!("{base}{path}"))
        .header("X-User-Id", operator_id.to_string())
        .header("X-App-Code", APP_CODE)
        .json(payload)
        .send()
        .await
        .map_err(|error| runtime(format!("导入服务调用失败：{error}")))?;
    read_ieh_payload(response).await
}

async fn ieh_get_json(path: &str, operator_id: u64) -> Result<Value, SvcError> {
    let (base, client) = ieh_client().await?;
    let response = client
        .get(format!("{base}{path}"))
        .header("X-User-Id", operator_id.to_string())
        .header("X-App-Code", APP_CODE)
        .send()
        .await
        .map_err(|error| runtime(format!("导入服务调用失败：{error}")))?;
    read_ieh_payload(response).await
}

/// 解 IEH 的 `Ro` 信封：成功返回 `extra`，失败取 `msg` 作为错误信息。
async fn read_ieh_payload(response: reqwest::Response) -> Result<Value, SvcError> {
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| runtime(format!("读取导入服务响应失败：{error}")))?;
    let payload: Value = serde_json::from_str(&text)
        .map_err(|_| runtime(format!("导入服务返回异常（HTTP {status}）")))?;
    if !status.is_success() || payload.get("result").and_then(Value::as_i64) != Some(1) {
        let message = payload
            .get("msg")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("导入服务调用失败（HTTP {status}）"));
        return Err(runtime(message));
    }
    Ok(payload.get("extra").cloned().unwrap_or(Value::Null))
}

fn invalid(message: impl Into<String>) -> SvcError {
    SvcError::Validation(ValidationError::new("import").with_message(message.into().into()))
}

fn runtime(message: impl Into<String>) -> SvcError {
    SvcError::Runtime(anyhow::anyhow!(message.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_parse_accepts_text_and_code() {
        assert_eq!(parse_format("csv").unwrap(), 0);
        assert_eq!(parse_format("XLSX").unwrap(), 1);
        assert_eq!(parse_format("0").unwrap(), 0);
        assert_eq!(parse_format("1").unwrap(), 1);
        assert!(parse_format("pdf").is_err());
    }

    #[test]
    fn column_json_rules() {
        let ok = r#"[{"source":"姓名","target":"name","kind":0,"required":true}]"#;
        assert!(validate_column_json(ok).is_ok());
        assert!(validate_column_json("").is_err());
        assert!(validate_column_json("{}").is_err());
        assert!(validate_column_json("[]").is_err());
        assert!(validate_column_json(r#"[{"source":"","target":"name"}]"#).is_err());
        assert!(validate_column_json(r#"[{"source":"姓名","target":""}]"#).is_err());
        assert!(validate_column_json(r#"[{"source":"姓名","target":"1name"}]"#).is_err());
        assert!(
            validate_column_json(
                r#"[{"source":"姓名","target":"name"},{"source":"名","target":"name"}]"#
            )
            .is_err()
        );
        assert!(validate_column_json(r#"[{"source":"年龄","target":"age","kind":9}]"#).is_err());
    }

    #[test]
    fn target_resolution_and_path_guard() {
        let adm = resolve_target("adm").unwrap();
        assert_eq!(adm.consul_name, "adm-rs-svr");
        assert_eq!(resolve_target("dtw-rs-svr").unwrap().code, "dtw");
        assert_eq!(resolve_target("msg-svr").unwrap().consul_name, "msg-rs-svr");
        assert!(resolve_target("ieh").is_err());

        let alarm = resolve_target("alarm").unwrap();
        assert_eq!(
            normalize_target_path(alarm, "/alarm/event-group/").unwrap(),
            "/alarm/event-group"
        );
        assert!(normalize_target_path(alarm, "/adm/user").is_err());
        assert!(normalize_target_path(alarm, "/alarm/../adm/user").is_err());
        assert!(normalize_target_path(alarm, "/alarm/{id}").is_err());
        assert!(normalize_target_path(alarm, "/alarm/").is_err());
    }

    #[test]
    fn token_is_32_hex_chars() {
        let token = random_token();
        assert_eq!(token.len(), 32);
        assert!(token.chars().all(|ch| ch.is_ascii_hexdigit()));
        assert_ne!(token, random_token());
    }

    #[test]
    fn ack_serializes_camel_case_errors() {
        let ack = ImportCallbackAck {
            errors: vec![row_error(3, "名称已存在")],
        };
        let text = serde_json::to_string(&ack).unwrap();
        assert_eq!(text, r#"{"errors":[{"rowNo":3,"message":"名称已存在"}]}"#);
    }
}
