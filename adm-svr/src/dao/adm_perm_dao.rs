use robotech::macros::dao;

/// # 权限
///
/// 一个权限 = 主体 + 操作；HTTP URN 见 `adm_perm_urn` 子表（一条权限可挂多条）。
/// 与角色的关联见 role_perm，与菜单的关联见 menu_perm。
///
/// 唯一键名与数据库里的约束名对齐（`ak_{列名_and_连接}_{表名}`），
/// 对不上就会把「重复键」的错误退化成 500。
#[dao(
    unique_keys: [
        ("group_id_and_name", "分组ID与名称"),
        ("subject_and_op", "主体与操作类型"),
    ],
    like_columns: [
        Column::Subject,
        Column::OpTypeCode,
        Column::Name,
        Column::Remark,
    ],
)]
pub struct AdmPermDao;

impl AdmPermDao {
    /// 关键字条件：权限主表的 LIKE_COLUMNS 与子表 URN 的 EXISTS 并列。
    ///
    /// 多关键字口径走 [`robotech::keyword::like_patterns`]：每个关键字各自用
    /// 「主表列 LIKE（OR） OR URN EXISTS」匹配一次，关键字之间取 AND；
    /// 用 EXISTS 而不是 JOIN，同一条权限挂的多条 URN 都命中时也只会返回一行。
    pub fn keyword_condition(keyword: &str) -> sea_orm::Condition {
        use sea_orm::sea_query::LikeExpr;

        let mut condition = sea_orm::Condition::all();
        for pattern in robotech::keyword::like_patterns(keyword) {
            let subquery = <crate::mo::adm_perm_urn::Entity as sea_orm::EntityTrait>::find();
            let subquery = sea_orm::QuerySelect::select_only(subquery);
            let subquery =
                sea_orm::QuerySelect::column(subquery, crate::mo::adm_perm_urn::Column::Id);
            let subquery = sea_orm::QueryFilter::filter(
                subquery,
                sea_orm::sea_query::Expr::cust("adm_perm_urn.perm_id = adm_perm.id"),
            );
            let subquery = sea_orm::QueryFilter::filter(
                subquery,
                sea_orm::ExprTrait::like(
                    sea_orm::sea_query::Func::lower(sea_orm::sea_query::Expr::col(
                        crate::mo::adm_perm_urn::Column::Urn,
                    )),
                    LikeExpr::new(pattern.clone())
                        .escape(robotech::keyword::LIKE_ESCAPE_CHAR),
                ),
            );
            let urn_exists =
                sea_orm::sea_query::Expr::exists(sea_orm::QueryTrait::into_query(subquery));

            condition = condition.add(
                robotech::dao::build_like_condition_any(&pattern, AdmPermDao::LIKE_COLUMNS)
                    .add(urn_exists),
            );
        }
        condition
    }
}
