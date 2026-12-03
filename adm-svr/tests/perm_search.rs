//! 权限列表关键字搜索：主表字段与子表 URN 并列。
//!
//! 需要本机 PostgreSQL（默认 `postgresql://admrs:admrs@localhost:5432/admrs`），
//! 可用 `ADM_TEST_DB_URL` / `DATABASE_URL` 覆盖；连不上时跳过并打印原因。
//! 测试在事务里建同名 TEMP 表，跑完回滚，不碰真实权限数据。

use adm_svr::dao::AdmPermDao;
use adm_svr::mo::adm_perm;
use sea_orm::{
    ConnectionTrait, Database, DatabaseConnection, EntityTrait, QueryFilter, TransactionTrait,
};

async fn connect() -> Option<DatabaseConnection> {
    let url = std::env::var("ADM_TEST_DB_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .unwrap_or_else(|_| "postgresql://admrs:admrs@localhost:5432/admrs".to_string());
    match Database::connect(&url).await {
        Ok(conn) => Some(conn),
        Err(err) => {
            eprintln!("跳过 URN 搜索单测：无法连接 {url}: {err}");
            None
        }
    }
}

async fn setup(tx: &impl ConnectionTrait) {
    tx.execute_unprepared(
        "CREATE TEMP TABLE adm_perm (
            id bigint PRIMARY KEY,
            group_id bigint NOT NULL,
            subject varchar(50) NOT NULL,
            op_type_code varchar(50) NOT NULL,
            name varchar(100) NOT NULL,
            sort_order int NOT NULL DEFAULT 0,
            remark varchar(50),
            enabled boolean NOT NULL DEFAULT true,
            creater_id bigint NOT NULL DEFAULT 0,
            create_ms bigint NOT NULL DEFAULT 0,
            updater_id bigint NOT NULL DEFAULT 0,
            update_ms bigint NOT NULL DEFAULT 0
        )",
    )
    .await
    .unwrap();
    tx.execute_unprepared(
        "CREATE TEMP TABLE adm_perm_urn (
            id bigint PRIMARY KEY,
            perm_id bigint NOT NULL,
            urn varchar(100) NOT NULL,
            enabled boolean NOT NULL DEFAULT true,
            remark varchar(50),
            creater_id bigint NOT NULL DEFAULT 0,
            create_ms bigint NOT NULL DEFAULT 0,
            updater_id bigint NOT NULL DEFAULT 0,
            update_ms bigint NOT NULL DEFAULT 0
        )",
    )
    .await
    .unwrap();
    tx.execute_unprepared(
        "INSERT INTO adm_perm (id, group_id, subject, op_type_code, name) VALUES
            (1, 1, '人员', 'query', '按条件查询'),
            (2, 1, '组织', 'query', '按条件查询')",
    )
    .await
    .unwrap();
    tx.execute_unprepared(
        "INSERT INTO adm_perm_urn (id, perm_id, urn) VALUES
            (1, 1, 'GET:/adm/person/{id}'),
            (2, 1, 'POST:/adm/person/save'),
            (3, 2, 'GET:/adm/org/list')",
    )
    .await
    .unwrap();
}

async fn search(tx: &impl ConnectionTrait, keyword: &str) -> Vec<i64> {
    adm_perm::Entity::find()
        .filter(AdmPermDao::keyword_condition(keyword))
        .all(tx)
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.id)
        .collect()
}

#[tokio::test]
async fn urn_search_deduplicates_multi_urn_hits() {
    let Some(db) = connect().await else { return };
    let tx = db.begin().await.unwrap();
    setup(&tx).await;

    // 同一权限的两条 URN 都命中 person，只能返回一条。
    assert_eq!(search(&tx, "person").await, vec![1]);
    // 大小写不敏感。
    assert_eq!(search(&tx, "PERSON").await, vec![1]);
    // 主表字段（主体/名称）仍可命中。
    assert_eq!(search(&tx, "人员").await, vec![1]);
    // 另一条权限通过 URN 命中。
    assert_eq!(search(&tx, "org").await, vec![2]);
    assert!(search(&tx, "nobody").await.is_empty());

    tx.rollback().await.unwrap();
}
