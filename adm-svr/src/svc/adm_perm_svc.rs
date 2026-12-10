//! # 权限服务
//!
//! 框架生成的 CRUD 之外，这里维护两件事：
//!
//! 1. **排序值**：与其它平铺实体一致，新增取同分组 `max + 1`，修改忽略客户端值，
//!    删除后同组后续记录前移；逻辑与 `#[sortable]` 生成的钩子保持一致；
//! 2. **URN 子表**：`adm_perm_urn` 与权限一对多，URN 全局唯一（1:1 权限）。新增 /
//!    修改时按 URN 合并：已有 URN 更新 `enabled`（人工停用标记随之落库），新增的按
//!    传入状态落库，列表里没有的删除；删除（单条与批量）时先清子表，避免外键
//!    RESTRICT 把删除挡下。人工停用的 URN 只能人工再启用，服务上报不会覆盖。

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use crate::dto::AdmPermUrnInput;
use crate::svc::SORT_PERM;
use crate::vo::AdmPermUrnItemVo;
use robotech::dao::sort::{
    SortGroupValue, compact_flat_after_delete, compact_flat_gaps, flat_move_group, next_sort_order,
};
use robotech::macros::svc;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, Set,
};
use validator::ValidationError;
use wheel_rs::time_utils::now_ms;

use crate::mo::{adm_perm, adm_perm_urn};

/// # 权限服务
///
/// 排序值由服务端维护；URN 子表随权限新增 / 修改 / 删除同步维护。
#[svc(
    before_add = sort_on_add,
    before_modify = sort_on_modify,
    after_add = save_urns_on_add,
    after_modify = save_urns_on_modify,
    before_del_by_id = delete_urns_on_delete,
    after_del_by_id = compact_on_delete,
    before_del_by_query_dto = delete_urns_on_batch_delete,
    after_del_by_query_dto = compact_on_batch_delete
)]
pub struct AdmPermSvc;

/// 新增时分配同分组末尾排序值。
#[allow(clippy::result_large_err)]
async fn sort_on_add<C>(mut dto: AdmPermAddDto, db: &C) -> Result<AdmPermAddDto, SvcError>
where
    C: ConnectionTrait + Sync,
{
    let group: Option<i64> = SortGroupValue::sort_group(dto.group_id);
    dto.sort_order = Some(next_sort_order(db, &SORT_PERM, group).await?);
    Ok(dto)
}

/// 修改时排序值一律由服务端接管；改分组时新组追加末尾、旧组前移。
#[allow(clippy::result_large_err)]
async fn sort_on_modify<C>(mut dto: AdmPermModifyDto, db: &C) -> Result<AdmPermModifyDto, SvcError>
where
    C: ConnectionTrait + Sync,
{
    dto.sort_order = None;
    let new_group: Option<Option<i64>> = dto.group_id.map(SortGroupValue::sort_group);
    if let (Some(new_group), Some(id)) = (new_group, dto.id) {
        let operator = {
            let value = dto._current_user_id.value();
            if value == 0 { None } else { Some(value) }
        };
        if let Some(next) = flat_move_group(db, &SORT_PERM, id.value(), new_group, operator).await?
        {
            dto.sort_order = Some(next);
        }
    }
    Ok(dto)
}

/// 新增成功后写入 URN 子表。
#[allow(clippy::result_large_err)]
async fn save_urns_on_add<C>(
    add_dto: AdmPermAddDto,
    mut one: AdmPermVo,
    db: &C,
) -> Result<AdmPermVo, SvcError>
where
    C: ConnectionTrait + Sync,
{
    let operator = add_dto._current_user_id.value();
    let urns = add_dto.urns.unwrap_or_default();
    let items = write_urns(one.id.value() as i64, &urns, operator, db).await?;
    one.urns = items.iter().map(|item| item.urn.clone()).collect();
    one.urn_items = items;
    Ok(one)
}

/// 修改成功后按 URN 合并子表；`urns` 不传表示不改。
#[allow(clippy::result_large_err)]
async fn save_urns_on_modify<C>(
    modify_dto: AdmPermModifyDto,
    mut one: AdmPermVo,
    db: &C,
) -> Result<AdmPermVo, SvcError>
where
    C: ConnectionTrait + Sync,
{
    let Some(urns) = modify_dto.urns else {
        let items = load_urn_items(one.id.value() as i64, db).await?;
        one.urns = items.iter().map(|item| item.urn.clone()).collect();
        one.urn_items = items;
        return Ok(one);
    };
    let operator = modify_dto._current_user_id.value();
    let items = write_urns(one.id.value() as i64, &urns, operator, db).await?;
    one.urns = items.iter().map(|item| item.urn.clone()).collect();
    one.urn_items = items;
    Ok(one)
}

/// 删除单条权限前先清子表，满足外键 RESTRICT。
#[allow(clippy::result_large_err)]
async fn delete_urns_on_delete<C>(id: U64, db: &C) -> Result<U64, SvcError>
where
    C: ConnectionTrait + Sync,
{
    adm_perm_urn::Entity::delete_many()
        .filter(adm_perm_urn::Column::PermId.eq(id.value() as i64))
        .exec(db)
        .await
        .map_err(robotech::dao::DaoError::parse_db_err)?;
    Ok(id)
}

/// 删除单条后压缩同组排序值。
#[allow(clippy::result_large_err)]
async fn compact_on_delete<C>(_id: U64, one: AdmPermVo, db: &C) -> Result<AdmPermVo, SvcError>
where
    C: ConnectionTrait + Sync,
{
    compact_flat_after_delete(
        db,
        &SORT_PERM,
        Some(one.group_id.value() as i64),
        one.sort_order,
        None,
    )
    .await?;
    Ok(one)
}

/// 批量删除前按同一查询条件清子表。
#[allow(clippy::result_large_err)]
async fn delete_urns_on_batch_delete<C>(
    dto: AdmPermQueryDto,
    db: &C,
) -> Result<AdmPermQueryDto, SvcError>
where
    C: ConnectionTrait + Sync,
{
    // 与框架 `del_by_query_dto` 保持完全一致的筛选口径：`_keyword` 也要参与，
    // 否则会把「本来不会被删除」的权限的 URN 一并清掉。
    let mut condition = dto.to_condition();
    if let Some(keyword) = &dto._keyword {
        condition = condition.add(build_like_condition(keyword, AdmPermDao::LIKE_COLUMNS));
    }
    let perm_ids: Vec<i64> = adm_perm::Entity::find()
        .filter(condition)
        .all(db)
        .await
        .map_err(robotech::dao::DaoError::parse_db_err)?
        .into_iter()
        .map(|row| row.id)
        .collect();
    if !perm_ids.is_empty() {
        adm_perm_urn::Entity::delete_many()
            .filter(adm_perm_urn::Column::PermId.is_in(perm_ids))
            .exec(db)
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;
    }
    Ok(dto)
}

/// 批量删除后压缩出现空洞的分组。
#[allow(clippy::result_large_err)]
async fn compact_on_batch_delete<C>(
    _dto: AdmPermQueryDto,
    rows_affected: u64,
    db: &C,
) -> Result<u64, SvcError>
where
    C: ConnectionTrait + Sync,
{
    compact_flat_gaps(db, &SORT_PERM).await?;
    Ok(rows_affected)
}

/// URN 长度上限，与 `adm_perm_urn.urn VARCHAR(100)` 保持一致。
const URN_MAX_LEN: usize = 100;
/// 允许的 HTTP 方法；小写也拒绝，保证 URN 字面量唯一可比较。
const URN_METHODS: [&str; 4] = ["GET", "POST", "PUT", "DELETE"];

fn invalid_urns(message: impl Into<String>) -> SvcError {
    let mut error = ValidationError::new("urns");
    error.message = Some(Cow::Owned(message.into()));
    SvcError::Validation(error)
}

/// 逐项校验并归一化 URN：去空白、拒绝重复/空值/超长/非 `METHOD:路径` 形态。
/// 返回 `(urn, enabled)`，enabled 来自表单上的逐条开关。
fn normalize_urns(urns: &[AdmPermUrnInput]) -> Result<Vec<(String, bool)>, SvcError> {
    let mut normalized = Vec::new();
    let mut seen = HashSet::new();
    for item in urns {
        let urn = item.urn.trim();
        if urn.is_empty() {
            continue;
        }
        if urn.chars().count() > URN_MAX_LEN {
            return Err(invalid_urns(format!(
                "URN 长度不能超过 {URN_MAX_LEN}：{urn}"
            )));
        }
        let Some((method, path)) = urn.split_once(':') else {
            return Err(invalid_urns(format!("URN 必须是 METHOD:路径 形态：{urn}")));
        };
        if !URN_METHODS.contains(&method) {
            return Err(invalid_urns(format!(
                "URN 方法必须是 GET/POST/PUT/DELETE：{urn}"
            )));
        }
        if path.is_empty() || !path.starts_with('/') || path.chars().any(char::is_whitespace) {
            return Err(invalid_urns(format!(
                "URN 路径必须是以 / 开头且不含空白的模板：{urn}"
            )));
        }
        if !seen.insert(urn.to_string()) {
            return Err(invalid_urns(format!("URN 重复：{urn}")));
        }
        normalized.push((urn.to_string(), item.enabled));
    }
    if normalized.is_empty() {
        return Err(invalid_urns(
            "URN 不能为空：每条权限至少需要一条 METHOD:路径",
        ));
    }
    Ok(normalized)
}

/// 按 URN 合并子表：已有 URN 更新 enabled（人工停用标记随 enabled 落库），
/// 新增的按传入 enabled 落库，列表里已经没有的删除。返回 URN 明细。
#[allow(clippy::result_large_err)]
async fn write_urns<C>(
    perm_id: i64,
    urns: &[AdmPermUrnInput],
    operator: u64,
    db: &C,
) -> Result<Vec<AdmPermUrnItemVo>, SvcError>
where
    C: ConnectionTrait + Sync,
{
    let normalized = normalize_urns(urns)?;
    let keep: HashSet<&str> = normalized.iter().map(|(urn, _)| urn.as_str()).collect();

    let existing = adm_perm_urn::Entity::find()
        .filter(adm_perm_urn::Column::PermId.eq(perm_id))
        .order_by_asc(adm_perm_urn::Column::Id)
        .all(db)
        .await
        .map_err(robotech::dao::DaoError::parse_db_err)?;

    let mut by_urn: HashMap<String, adm_perm_urn::Model> = existing
        .into_iter()
        .map(|row| (row.urn.clone(), row))
        .collect();

    let stale_ids: Vec<i64> = by_urn
        .iter()
        .filter(|(urn, _)| !keep.contains(urn.as_str()))
        .map(|(_, row)| row.id)
        .collect();
    if !stale_ids.is_empty() {
        adm_perm_urn::Entity::delete_many()
            .filter(adm_perm_urn::Column::Id.is_in(stale_ids))
            .exec(db)
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;
    }

    let now = now_ms() as i64;
    let mut items = Vec::with_capacity(normalized.len());
    for (urn, enabled) in normalized {
        if let Some(row) = by_urn.remove(&urn) {
            let id = row.id;
            let remark = row.remark.clone();
            // enabled 由表单控制；manual_disabled 记录来源：人工停用只能人工恢复。
            if row.enabled != enabled || row.manual_disabled != !enabled {
                let mut active: adm_perm_urn::ActiveModel = row.into();
                active.enabled = Set(enabled);
                active.manual_disabled = Set(!enabled);
                active.updater_id = Set(operator as i64);
                active.update_ms = Set(now);
                active
                    .update(db)
                    .await
                    .map_err(robotech::dao::DaoError::parse_db_err)?;
            }
            items.push(AdmPermUrnItemVo {
                id: (id as u64).into(),
                urn,
                enabled,
                remark,
            });
        } else {
            let id = idworker::next_id()
                .map(|id| id as i64)
                .map_err(|error| SvcError::Runtime(anyhow::anyhow!(error.to_string())))?;
            adm_perm_urn::ActiveModel {
                id: Set(id),
                perm_id: Set(perm_id),
                urn: Set(urn.clone()),
                enabled: Set(enabled),
                manual_disabled: Set(!enabled),
                remark: Set(None),
                creater_id: Set(operator as i64),
                create_ms: Set(now),
                updater_id: Set(operator as i64),
                update_ms: Set(now),
            }
            .insert(db)
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;
            items.push(AdmPermUrnItemVo {
                id: (id as u64).into(),
                urn,
                enabled,
                remark: None,
            });
        }
    }
    Ok(items)
}

/// 读某个权限的 URN 明细（按主键顺序）。
#[allow(clippy::result_large_err)]
async fn load_urn_items<C>(perm_id: i64, db: &C) -> Result<Vec<AdmPermUrnItemVo>, SvcError>
where
    C: ConnectionTrait + Sync,
{
    Ok(adm_perm_urn::Entity::find()
        .filter(adm_perm_urn::Column::PermId.eq(perm_id))
        .order_by_asc(adm_perm_urn::Column::Id)
        .all(db)
        .await
        .map_err(robotech::dao::DaoError::parse_db_err)?
        .into_iter()
        .map(urn_item_from_model)
        .collect())
}

fn urn_item_from_model(row: adm_perm_urn::Model) -> AdmPermUrnItemVo {
    AdmPermUrnItemVo {
        id: (row.id as u64).into(),
        urn: row.urn,
        enabled: row.enabled,
        remark: row.remark,
    }
}

impl AdmPermSvc {
    /// # 给权限 VO 批量回填 URN
    ///
    /// 框架生成的列表/详情方法只读主表，URN 在子表里；读接口统一在返回前调用
    /// 本方法，一次查询按 `perm_id` 分组回填，避免 N+1。
    #[allow(clippy::result_large_err)]
    pub async fn attach_urns(mut perms: Vec<AdmPermVo>) -> Result<Vec<AdmPermVo>, SvcError> {
        if perms.is_empty() {
            return Ok(perms);
        }
        let db = robotech::db::get_db_conn()?;
        let perm_ids: Vec<i64> = perms.iter().map(|perm| perm.id.value() as i64).collect();
        let mut by_perm: HashMap<i64, Vec<AdmPermUrnItemVo>> = HashMap::new();
        for row in adm_perm_urn::Entity::find()
            .filter(adm_perm_urn::Column::PermId.is_in(perm_ids))
            .order_by_asc(adm_perm_urn::Column::Id)
            .all(db.as_ref())
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?
        {
            by_perm
                .entry(row.perm_id)
                .or_default()
                .push(urn_item_from_model(row));
        }
        for perm in &mut perms {
            let items = by_perm
                .remove(&(perm.id.value() as i64))
                .unwrap_or_default();
            perm.urns = items.iter().map(|item| item.urn.clone()).collect();
            perm.urn_items = items;
        }
        Ok(perms)
    }
}

/// QueryDto 条件：原条件 + 关键字（主表字段与子表 URN 并列）。
fn query_dto_condition(dto: &AdmPermQueryDto) -> sea_orm::Condition {
    let mut condition = dto.to_condition();
    if let Some(keyword) = &dto._keyword {
        condition = condition.add(AdmPermDao::keyword_condition(keyword));
    }
    condition
}

/// 检索参数条件：原条件 + 关键字（主表字段与子表 URN 并列）。
fn search_params_condition(params: &robotech::dao::SearchParams) -> sea_orm::Condition {
    let mut condition = params.to_condition::<adm_perm::Column>();
    if let Some(keyword) = params.keyword() {
        condition = condition.add(AdmPermDao::keyword_condition(keyword));
    }
    condition
}

impl AdmPermSvc {
    /// # 列表查询（关键字支持 URN）
    #[db_unwrap]
    pub async fn list_by_query_dto_urn_search<C>(
        dto: AdmPermQueryDto,
        db: Option<&C>,
    ) -> Result<Ro<Vec<AdmPermVo>>, SvcError>
    where
        C: ConnectionTrait,
    {
        let condition = query_dto_condition(&dto);
        let all =
            AdmPermDao::list_by_condition::<_, AdmPermVo>(condition, &dto._order_by, db).await?;
        Ok(Ro::success("查询成功".to_string()).extra(Some(all)))
    }

    /// # 分页查询（关键字支持 URN）
    #[db_unwrap]
    pub async fn page_by_query_dto_urn_search<C>(
        dto: AdmPermQueryDto,
        db: Option<&C>,
    ) -> Result<Ro<PageRx<AdmPermVo>>, SvcError>
    where
        C: ConnectionTrait,
    {
        let condition = query_dto_condition(&dto);
        let page_num = dto._page.unwrap_or(U64(1));
        let page_size = dto._size.unwrap_or(U64(10));
        let (page_num, total, models) = AdmPermDao::page_by_condition::<_, AdmPermVo>(
            condition,
            &dto._order_by,
            page_num,
            page_size,
            db,
        )
        .await?;
        Ok(Ro::success("查询成功".to_string()).extra(Some(
            PageRx::builder()
                .total(total)
                .page_num(page_num)
                .list(models)
                .build(),
        )))
    }

    /// # 条件统计（关键字支持 URN，与列表口径一致）
    #[db_unwrap]
    pub async fn count_by_query_dto_urn_search<C>(
        dto: AdmPermQueryDto,
        db: Option<&C>,
    ) -> Result<Ro<U64>, SvcError>
    where
        C: ConnectionTrait,
    {
        let count = AdmPermDao::count_by_condition(query_dto_condition(&dto), db).await?;
        Ok(Ro::success("统计成功".to_string()).extra(Some(count)))
    }

    /// # 按 ID 检索（关键字支持 URN）
    #[db_unwrap]
    pub async fn search_by_id_urn_search<C>(
        id: U64,
        params: robotech::dao::SearchParams,
        db: Option<&C>,
    ) -> Result<Ro<AdmPermVo>, SvcError>
    where
        C: ConnectionTrait,
    {
        let condition = search_params_condition(&params);
        let query = adm_perm::Entity::find()
            .filter(robotech::dao::data_scope_condition("adm_perm", condition))
            .filter(adm_perm::Column::Id.eq(id.value() as i64));
        let one = query
            .into_model::<AdmPermVo>()
            .one(db)
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;
        Ok(Ro::success("查询成功".to_string()).extra(one))
    }

    /// # 按检索参数获取单条（关键字支持 URN）
    #[db_unwrap]
    pub async fn search_by_condition_urn_search<C>(
        params: robotech::dao::SearchParams,
        db: Option<&C>,
    ) -> Result<Ro<AdmPermVo>, SvcError>
    where
        C: ConnectionTrait,
    {
        let condition = search_params_condition(&params);
        let query = adm_perm::Entity::find()
            .filter(robotech::dao::data_scope_condition("adm_perm", condition));
        let one = query
            .into_model::<AdmPermVo>()
            .one(db)
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;
        Ok(Ro::success("查询成功".to_string()).extra(one))
    }

    /// # 检索列表（关键字支持 URN）
    #[db_unwrap]
    pub async fn search_list_urn_search<C>(
        params: robotech::dao::SearchParams,
        db: Option<&C>,
    ) -> Result<Ro<Vec<AdmPermVo>>, SvcError>
    where
        C: ConnectionTrait,
    {
        let query = adm_perm::Entity::find().filter(robotech::dao::data_scope_condition(
            "adm_perm",
            search_params_condition(&params),
        ));
        let all = params
            .apply_order_by::<adm_perm::Column, _>(query)
            .into_model::<AdmPermVo>()
            .all(db)
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;
        Ok(Ro::success("查询成功".to_string()).extra(Some(all)))
    }

    /// # 检索分页（关键字支持 URN）
    #[db_unwrap]
    pub async fn search_page_urn_search<C>(
        params: robotech::dao::SearchParams,
        db: Option<&C>,
    ) -> Result<Ro<PageRx<AdmPermVo>>, SvcError>
    where
        C: ConnectionTrait,
    {
        let query = adm_perm::Entity::find().filter(robotech::dao::data_scope_condition(
            "adm_perm",
            search_params_condition(&params),
        ));
        let query = params.apply_order_by::<adm_perm::Column, _>(query);
        let paginator = query
            .into_model::<AdmPermVo>()
            .paginate(db, params.size().value());
        let total = paginator
            .num_items()
            .await
            .map_err(robotech::dao::DaoError::from)?;
        if total == 0 {
            return Ok(Ro::success("查询成功".to_string()).extra(Some(
                PageRx::builder()
                    .total(U64(0))
                    .page_num(U64(1))
                    .list(Vec::new())
                    .build(),
            )));
        }
        let total_pages = total / params.size().value()
            + if total % params.size().value() > 0 {
                1
            } else {
                0
            };
        let mut page_num = params.page().value();
        if page_num > total_pages {
            page_num = total_pages;
        }
        let models = paginator
            .fetch_page(page_num - 1)
            .await
            .map_err(robotech::dao::DaoError::from)?;
        Ok(Ro::success("查询成功".to_string()).extra(Some(
            PageRx::builder()
                .total(U64(total))
                .page_num(U64(page_num))
                .list(models)
                .build(),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(items: &[&str]) -> Vec<AdmPermUrnInput> {
        items
            .iter()
            .map(|item| AdmPermUrnInput {
                urn: item.to_string(),
                enabled: true,
            })
            .collect()
    }

    #[test]
    fn normalize_urns_trims_and_keeps_enabled() {
        let mut items = raw(&[" GET:/adm/user ", "POST:/adm/user/save"]);
        items[1].enabled = false;
        let urns = normalize_urns(&items).unwrap();
        assert_eq!(
            urns,
            vec![
                ("GET:/adm/user".to_string(), true),
                ("POST:/adm/user/save".to_string(), false),
            ]
        );
    }

    #[test]
    fn normalize_urns_rejects_duplicates() {
        assert!(normalize_urns(&raw(&["GET:/adm/user", " GET:/adm/user "])).is_err());
    }

    #[test]
    fn normalize_urns_rejects_empty() {
        assert!(normalize_urns(&raw(&["", "   "])).is_err());
        assert!(normalize_urns(&[]).is_err());
    }

    #[test]
    fn normalize_urns_rejects_bad_method_or_path() {
        assert!(normalize_urns(&raw(&["get:/adm/user"])).is_err());
        assert!(normalize_urns(&raw(&["PATCH:/adm/user"])).is_err());
        assert!(normalize_urns(&raw(&["GET:adm/user"])).is_err());
        assert!(normalize_urns(&raw(&["GET:/adm/user x"])).is_err());
        assert!(normalize_urns(&raw(&["GET:/adm/user"])).is_ok());
    }

    #[test]
    fn normalize_urns_rejects_too_long() {
        let long = format!("GET:/{}", "a".repeat(URN_MAX_LEN));
        assert!(normalize_urns(&raw(&[&long])).is_err());
    }
}
