use crate::dto::{AdmPersonAddDto, AdmPersonModifyDto, AdmPersonSaveDto, AdmPersonSyncDto};
use crate::utils::normalize_id_card;
use robotech::macros::svc;
use wheel_rs::pinyin_utils::name_pinyin;

/// 拼音列宽上限，与 `adm_person.name_pinyin_*` 的 VARCHAR(200) 对齐
const PINYIN_MAX_CHARS: usize = 200;

/// # 人员（自然人）服务
///
/// 批量查询返回 `AdmPersonListVo`：姓名按业务要求回显原值，手机号、邮箱、
/// 身份证三个字段只出遮蔽结果；单条详情继续用 `AdmPersonVo` 回显原值。
///
/// 全拼 / 简拼两列不手工维护：`name_pinyin_custom = false`（默认）时新增和修改
/// 按姓名自动重算并覆盖请求值，`true` 时保留手工填写的值；`save` / `upsert`
/// 委托到 add / modify，同样生效。
///
/// `/sync` 是 CDC 复制入口，源端不提供拼音列：姓名为空原样放过，`custom = true`
/// 保留原值，请求已带非空拼音则优先使用，其余情况按姓名补算（见
/// `fill_name_pinyin_on_sync`）。
///
/// `SyncDto` / `ModifyDto` / `SaveDto` 的字段级 `validate` 被框架刻意去掉，
/// 所以身份证格式在服务层再校验一次；`AddDto` 仍由 DTO 自带的
/// `@check is_id_card_cn` 兜底。
#[svc(
    list_vo = AdmPersonListVo,
    before_add = prepare_on_add,
    before_modify = prepare_on_modify,
    before_save = validate_id_card_on_save,
    before_sync = prepare_on_sync
)]
pub struct AdmPersonSvc;

/// # 新增人员前补拼音
///
/// `name_pinyin_custom = true` 时保留调用方填写的简拼 / 全拼；否则按姓名
/// 重算，未传姓名时保持原样，由 `AddDto` 的必填校验兜底。
pub async fn prepare_on_add<C>(
    mut dto: AdmPersonAddDto,
    _db: &C,
) -> Result<AdmPersonAddDto, SvcError>
where
    C: ConnectionTrait,
{
    dto.name_pinyin_custom = fill_name_pinyin(
        dto.name.as_deref(),
        dto.name_pinyin_custom,
        &mut dto.name_pinyin_abbr,
        &mut dto.name_pinyin_full,
    );
    Ok(dto)
}

/// # 修改人员前校验身份证并补拼音
pub async fn prepare_on_modify<C>(
    mut dto: AdmPersonModifyDto,
    _db: &C,
) -> Result<AdmPersonModifyDto, SvcError>
where
    C: ConnectionTrait,
{
    dto.id_card = normalize_id_card(dto.id_card)?;
    dto.name_pinyin_custom = fill_name_pinyin(
        dto.name.as_deref(),
        dto.name_pinyin_custom,
        &mut dto.name_pinyin_abbr,
        &mut dto.name_pinyin_full,
    );
    Ok(dto)
}

/// # 按姓名写入拼音列
///
/// `custom` 为 `Some(true)` 时保留调用方填写的简拼 / 全拼，不重算；姓名为
/// `None`（请求没传这一列）时不动拼音。其余情况按姓名重算，并把标记明确
/// 落成 `false`，避免「标记为自定义、值却是自动生成」的错配。
fn fill_name_pinyin(
    name: Option<&str>,
    custom: Option<bool>,
    name_pinyin_abbr: &mut Option<Option<String>>,
    name_pinyin_full: &mut Option<Option<String>>,
) -> Option<bool> {
    if custom == Some(true) {
        return custom;
    }
    let Some(name) = name else {
        return custom;
    };
    let (abbr, full) = name_pinyin(name);
    *name_pinyin_abbr = Some(abbr.map(|value| truncate_chars(value, PINYIN_MAX_CHARS)));
    *name_pinyin_full = Some(full.map(|value| truncate_chars(value, PINYIN_MAX_CHARS)));
    Some(false)
}

/// 按字符数截断，避免超长的少数民族姓名把拼音列撑爆
fn truncate_chars(value: String, max: usize) -> String {
    if value.chars().count() <= max {
        return value;
    }
    value.chars().take(max).collect()
}

/// # 同步时按姓名补拼音
///
/// 与 `fill_name_pinyin` 的区别是**不覆盖请求已带的拼音**：CDC 重放可能已经
/// 带了值，重算只作为缺省补齐。规则：
///
/// - `custom = Some(true)`：完全不动，保留调用方填写的简拼 / 全拼；
/// - 姓名为 `None` 或全空白：不动，避免把库里已有的拼音清空；
/// - 简拼、全拼各自判断：请求带非空值就保留，否则按姓名计算并截断到
///   `PINYIN_MAX_CHARS` 个字符。
///
/// 返回值是原样透传的 `custom`，不在这里改写标记：源端没这一列，`None` 表示
/// 「不修改」，插入时由库默认值 `false` 兜底。
fn fill_name_pinyin_on_sync(
    name: Option<&str>,
    custom: Option<bool>,
    name_pinyin_abbr: &mut Option<Option<String>>,
    name_pinyin_full: &mut Option<Option<String>>,
) -> Option<bool> {
    if custom == Some(true) {
        return custom;
    }
    let Some(name) = name.filter(|value| !value.trim().is_empty()) else {
        return custom;
    };
    let (abbr, full) = name_pinyin(name);
    if !has_pinyin(name_pinyin_abbr.as_ref()) {
        *name_pinyin_abbr = Some(abbr.map(|value| truncate_chars(value, PINYIN_MAX_CHARS)));
    }
    if !has_pinyin(name_pinyin_full.as_ref()) {
        *name_pinyin_full = Some(full.map(|value| truncate_chars(value, PINYIN_MAX_CHARS)));
    }
    custom
}

/// 请求里的拼音列是否已带非空内容（空白串按空处理）
fn has_pinyin(value: Option<&Option<String>>) -> bool {
    matches!(value, Some(Some(text)) if !text.trim().is_empty())
}

/// # 保存（upsert）人员前校验身份证
pub async fn validate_id_card_on_save(
    mut dto: AdmPersonSaveDto,
) -> Result<AdmPersonSaveDto, SvcError> {
    dto.id_card = normalize_id_card(dto.id_card)?;
    Ok(dto)
}

/// # 同步人员前归一化身份证并补拼音
///
/// `/sync` 是 CDC 的复制入口，源端脏数据不能靠数据库列类型兜住；
/// 校验失败会返回 `result<0`，同步任务按 fatal 进死信留痕。
///
/// 源端没有拼音列，姓名非空且未声明自定义时在这里补算，规则见
/// `fill_name_pinyin_on_sync`。
pub async fn prepare_on_sync<C>(
    dto: AdmPersonSyncDto,
    _db: &C,
) -> Result<AdmPersonSyncDto, SvcError>
where
    C: ConnectionTrait,
{
    prepare_on_sync_dto(dto)
}

/// 同步 DTO 的纯处理，单独拆出来便于单测：身份证归一化 + 拼音补算
fn prepare_on_sync_dto(mut dto: AdmPersonSyncDto) -> Result<AdmPersonSyncDto, SvcError> {
    dto.id_card = normalize_id_card(dto.id_card)?;
    fill_name_pinyin_on_sync(
        dto.name.as_deref(),
        dto.name_pinyin_custom,
        &mut dto.name_pinyin_abbr,
        &mut dto.name_pinyin_full,
    );
    Ok(dto)
}

#[cfg(test)]
mod tests {
    use super::{PINYIN_MAX_CHARS, prepare_on_sync_dto};
    use crate::dto::AdmPersonSyncDto;

    /// `/sync` 请求体最小骨架：带一个合法身份证，避免每例都重复
    fn sync_dto() -> AdmPersonSyncDto {
        AdmPersonSyncDto {
            id_card: Some(Some("11010519491231002X".to_string())),
            ..Default::default()
        }
    }

    #[test]
    fn sync_fills_both_pinyin_from_name() {
        let dto = prepare_on_sync_dto(AdmPersonSyncDto {
            name: Some("李雷".to_string()),
            ..sync_dto()
        })
        .unwrap();

        assert_eq!(dto.name_pinyin_abbr, Some(Some("LL".to_string())));
        assert_eq!(dto.name_pinyin_full, Some(Some("lilei".to_string())));
    }

    #[test]
    fn sync_keeps_request_pinyin_when_present() {
        let dto = prepare_on_sync_dto(AdmPersonSyncDto {
            name: Some("李雷".to_string()),
            name_pinyin_abbr: Some(Some("REQ".to_string())),
            name_pinyin_full: None,
            ..sync_dto()
        })
        .unwrap();

        // 简拼已有值不覆盖，全拼缺失时补算
        assert_eq!(dto.name_pinyin_abbr, Some(Some("REQ".to_string())));
        assert_eq!(dto.name_pinyin_full, Some(Some("lilei".to_string())));
    }

    #[test]
    fn sync_blank_request_pinyin_is_treated_as_missing() {
        let dto = prepare_on_sync_dto(AdmPersonSyncDto {
            name: Some("李雷".to_string()),
            name_pinyin_abbr: Some(Some("   ".to_string())),
            name_pinyin_full: Some(Some(String::new())),
            ..sync_dto()
        })
        .unwrap();

        assert_eq!(dto.name_pinyin_abbr, Some(Some("LL".to_string())));
        assert_eq!(dto.name_pinyin_full, Some(Some("lilei".to_string())));
    }

    #[test]
    fn sync_leaves_pinyin_untouched_when_custom() {
        let dto = prepare_on_sync_dto(AdmPersonSyncDto {
            name: Some("李雷".to_string()),
            name_pinyin_custom: Some(true),
            name_pinyin_abbr: Some(Some("手工".to_string())),
            name_pinyin_full: None,
            ..sync_dto()
        })
        .unwrap();

        assert_eq!(dto.name_pinyin_custom, Some(true));
        assert_eq!(dto.name_pinyin_abbr, Some(Some("手工".to_string())));
        assert_eq!(dto.name_pinyin_full, None);
    }

    #[test]
    fn sync_leaves_pinyin_untouched_when_name_missing_or_blank() {
        for name in [None, Some("   ".to_string())] {
            let dto = prepare_on_sync_dto(AdmPersonSyncDto {
                name,
                name_pinyin_abbr: Some(Some("OLD".to_string())),
                name_pinyin_full: Some(Some("old".to_string())),
                ..sync_dto()
            })
            .unwrap();

            assert_eq!(dto.name_pinyin_abbr, Some(Some("OLD".to_string())));
            assert_eq!(dto.name_pinyin_full, Some(Some("old".to_string())));
        }
    }

    #[test]
    fn sync_truncates_generated_pinyin_to_column_width() {
        let dto = prepare_on_sync_dto(AdmPersonSyncDto {
            name: Some("张".repeat(PINYIN_MAX_CHARS + 100)),
            ..sync_dto()
        })
        .unwrap();

        let abbr = dto.name_pinyin_abbr.flatten().unwrap();
        let full = dto.name_pinyin_full.flatten().unwrap();
        assert_eq!(abbr.chars().count(), PINYIN_MAX_CHARS);
        assert_eq!(full.chars().count(), PINYIN_MAX_CHARS);
    }

    #[test]
    fn sync_still_rejects_invalid_id_card() {
        assert!(
            prepare_on_sync_dto(AdmPersonSyncDto {
                name: Some("李雷".to_string()),
                id_card: Some(Some("452****034".to_string())),
                ..sync_dto()
            })
            .is_err()
        );
    }

    #[test]
    fn sync_trims_valid_id_card() {
        let dto = prepare_on_sync_dto(AdmPersonSyncDto {
            name: Some("李雷".to_string()),
            id_card: Some(Some(" 11010519491231002X ".to_string())),
            ..sync_dto()
        })
        .unwrap();

        assert_eq!(dto.id_card, Some(Some("11010519491231002X".to_string())));
    }
}
