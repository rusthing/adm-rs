use robotech::macros::ctrl;

/// # 权限控制器（CRUD）
///
/// 路由前缀 `/adm/perm`。读接口跳过宏生成，改为在返回前回填 `adm_perm_urn`
/// 子表里的 URN 列表；其余 CRUD 与检索接口仍由宏生成。
#[ctrl(skip: [
    get_by_id,
    get_by_query_dto,
    list_by_query_dto,
    page_by_query_dto,
    count_by_query_dto,
    search_by_id,
    search_by_condition,
    search_list,
    search_page
])]
struct AdmPermCtrl;

/// 单条权限回填 URN。
async fn fill_one(mut vo: AdmPermVo) -> Result<AdmPermVo, CtrlError> {
    let mut filled = AdmPermSvc::attach_urns(vec![vo.clone()]).await?;
    if let Some(item) = filled.pop() {
        vo = item;
    }
    Ok(vo)
}

/// 批量权限回填 URN。
async fn fill_many(perms: Vec<AdmPermVo>) -> Result<Vec<AdmPermVo>, CtrlError> {
    Ok(AdmPermSvc::attach_urns(perms).await?)
}

/// # 根据 ID 获取权限（含 URN）
#[utoipa::path(
    get,
    path = "/adm/perm/{id}",
    params(
        ("id" = U64, Path, description = "记录的唯一标识符")
    ),
    responses(
        (status = OK, body = Ro<AdmPermVo>)
    )
)]
#[log_call]
pub async fn get_by_id(Path(id): Path<U64>) -> Result<Json<Ro<AdmPermVo>>, CtrlError> {
    let mut ro = AdmPermSvc::get_by_id::<DatabaseConnection>(id, None).await?;
    if let Some(vo) = ro.extra.take() {
        ro.extra = Some(fill_one(vo).await?);
    }
    Ok(Json(ro))
}

/// # 根据查询参数获取权限（含 URN）
#[utoipa::path(
    get,
    path = "/adm/perm",
    params(AdmPermQueryDto),
    responses(
        (status = OK, body = Ro<AdmPermVo>)
    )
)]
#[log_call]
pub async fn get_by_query_dto(
    Query(dto): Query<AdmPermQueryDto>,
) -> Result<Json<Ro<AdmPermVo>>, CtrlError> {
    let mut ro = AdmPermSvc::get_by_query_dto::<DatabaseConnection>(dto, None).await?;
    if let Some(vo) = ro.extra.take() {
        ro.extra = Some(fill_one(vo).await?);
    }
    Ok(Json(ro))
}

/// # 查询权限列表（含 URN）
#[utoipa::path(
    get,
    path = "/adm/perm/list",
    params(AdmPermQueryDto),
    responses(
        (status = OK, body = Ro<Vec<AdmPermVo>>)
    )
)]
#[log_call]
pub async fn list_by_query_dto(
    Query(dto): Query<AdmPermQueryDto>,
) -> Result<Json<Ro<Vec<AdmPermVo>>>, CtrlError> {
    let mut ro = AdmPermSvc::list_by_query_dto_urn_search::<DatabaseConnection>(dto, None).await?;
    if let Some(perms) = ro.extra.take() {
        ro.extra = Some(fill_many(perms).await?);
    }
    Ok(Json(ro))
}

/// # 分页查询权限列表（含 URN）
#[utoipa::path(
    get,
    path = "/adm/perm/page",
    params(AdmPermQueryDto),
    responses(
        (status = OK, body = Ro<PageRx<AdmPermVo>>)
    )
)]
#[log_call]
pub async fn page_by_query_dto(
    Query(dto): Query<AdmPermQueryDto>,
) -> Result<Json<Ro<PageRx<AdmPermVo>>>, CtrlError> {
    let mut ro = AdmPermSvc::page_by_query_dto_urn_search::<DatabaseConnection>(dto, None).await?;
    if let Some(page) = ro.extra.as_mut() {
        page.list = fill_many(std::mem::take(&mut page.list)).await?;
    }
    Ok(Json(ro))
}

/// # 统计权限数量（关键字支持 URN）
#[utoipa::path(
    get,
    path = "/adm/perm/count",
    params(AdmPermQueryDto),
    responses(
        (status = OK, body = Ro<U64>)
    )
)]
#[log_call]
pub async fn count_by_query_dto(
    Query(dto): Query<AdmPermQueryDto>,
) -> Result<Json<Ro<U64>>, CtrlError> {
    let ro = AdmPermSvc::count_by_query_dto_urn_search::<DatabaseConnection>(dto, None).await?;
    Ok(Json(ro))
}

/// # 按 ID 检索权限（含 URN）
#[utoipa::path(
    get,
    path = "/adm/perm/search/{id}",
    params(
        ("id" = U64, Path, description = "记录的唯一标识符")
    ),
    responses(
        (status = OK, body = Ro<AdmPermVo>)
    )
)]
#[log_call]
pub async fn search_by_id(
    Path(id): Path<U64>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<Ro<AdmPermVo>>, CtrlError> {
    let params = SearchParams::from_query(&query);
    let mut ro =
        AdmPermSvc::search_by_id_urn_search::<DatabaseConnection>(id, params, None).await?;
    if let Some(vo) = ro.extra.take() {
        ro.extra = Some(fill_one(vo).await?);
    }
    Ok(Json(ro))
}

/// # 按检索参数获取权限（含 URN）
#[utoipa::path(
    get,
    path = "/adm/perm/search",
    responses(
        (status = OK, body = Ro<AdmPermVo>)
    )
)]
#[log_call]
pub async fn search_by_condition(
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<Ro<AdmPermVo>>, CtrlError> {
    let params = SearchParams::from_query(&query);
    let mut ro =
        AdmPermSvc::search_by_condition_urn_search::<DatabaseConnection>(params, None).await?;
    if let Some(vo) = ro.extra.take() {
        ro.extra = Some(fill_one(vo).await?);
    }
    Ok(Json(ro))
}

/// # 检索权限列表（含 URN）
#[utoipa::path(
    get,
    path = "/adm/perm/search/list",
    responses(
        (status = OK, body = Ro<Vec<AdmPermVo>>)
    )
)]
#[log_call]
pub async fn search_list(
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<Ro<Vec<AdmPermVo>>>, CtrlError> {
    let params = SearchParams::from_query(&query);
    let mut ro = AdmPermSvc::search_list_urn_search::<DatabaseConnection>(params, None).await?;
    if let Some(perms) = ro.extra.take() {
        ro.extra = Some(fill_many(perms).await?);
    }
    Ok(Json(ro))
}

/// # 检索分页权限列表（含 URN）
#[utoipa::path(
    get,
    path = "/adm/perm/search/page",
    responses(
        (status = OK, body = Ro<PageRx<AdmPermVo>>)
    )
)]
#[log_call]
pub async fn search_page(
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<Ro<PageRx<AdmPermVo>>>, CtrlError> {
    let params = SearchParams::from_query(&query);
    let mut ro = AdmPermSvc::search_page_urn_search::<DatabaseConnection>(params, None).await?;
    if let Some(page) = ro.extra.as_mut() {
        page.list = fill_many(std::mem::take(&mut page.list)).await?;
    }
    Ok(Json(ro))
}
