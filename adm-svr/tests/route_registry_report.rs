//! # 路由上报：分组路径、幂等与人工改动保护
//!
//! 需要本机 PostgreSQL（默认 `postgresql://admrs:admrs@localhost:5432/admrs`），
//! 可用 `ADM_TEST_DB_URL` / `DATABASE_URL` 覆盖；连不上时跳过并打印原因。
//! 测试在事务里建同名 TEMP 表，跑完回滚，不碰真实权限数据。

use adm_svr::mo::{adm_perm, adm_perm_group, adm_perm_urn};
use adm_svr::svc::{AdmRouteRegistrySvc, RouteReportDto, RouteTemplateDto};
use idworker::IdWorkerConfig;
use sea_orm::{
    ActiveModelTrait, ConnectionTrait, Database, DatabaseConnection, EntityTrait, Set,
    TransactionTrait,
};

async fn connect() -> Option<DatabaseConnection> {
    let url = std::env::var("ADM_TEST_DB_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .unwrap_or_else(|_| "postgresql://admrs:admrs@localhost:5432/admrs".to_string());
    match Database::connect(&url).await {
        Ok(conn) => Some(conn),
        Err(err) => {
            eprintln!("跳过路由上报单测：无法连接 {url}: {err}");
            None
        }
    }
}

async fn setup(tx: &impl ConnectionTrait) {
    tx.execute_unprepared(
        "CREATE TEMP TABLE adm_perm_group (
            id bigint PRIMARY KEY,
            tree_code varchar(30) NOT NULL,
            name varchar(50) NOT NULL,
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
        "CREATE TEMP TABLE adm_perm (
            id bigint PRIMARY KEY,
            group_id bigint NOT NULL,
            subject varchar(50) NOT NULL,
            op_type_code varchar(50) NOT NULL,
            name varchar(50) NOT NULL,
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
            manual_disabled boolean NOT NULL DEFAULT false,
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
        "CREATE TEMP TABLE adm_route_registry (
            id bigint PRIMARY KEY,
            svc_code varchar(50) NOT NULL,
            method varchar(10) NOT NULL,
            route_shape varchar(200) NOT NULL,
            path_template varchar(200) NOT NULL,
            reported_template varchar(200),
            perm_id bigint,
            state varchar(20) NOT NULL,
            version_hash varchar(64) NOT NULL,
            first_seen_ms bigint NOT NULL,
            last_seen_ms bigint NOT NULL,
            creater_id bigint NOT NULL DEFAULT 0,
            create_ms bigint NOT NULL DEFAULT 0,
            updater_id bigint NOT NULL DEFAULT 0,
            update_ms bigint NOT NULL DEFAULT 0
        )",
    )
    .await
    .unwrap();
    tx.execute_unprepared(
        "INSERT INTO adm_perm_group (id, tree_code, name, remark)
         VALUES (1, '001', '平台管理', '测试根分组')",
    )
    .await
    .unwrap();
}

fn route(method: &str, template: &str, group: &str) -> RouteTemplateDto {
    RouteTemplateDto {
        method: method.to_string(),
        template: template.to_string(),
        name: format!("测试-{method}"),
        subject: "测试".to_string(),
        op_type: match method {
            "POST" => "add",
            "PUT" => "modify",
            "DELETE" => "del",
            _ => "query",
        }
        .to_string(),
        group: group.to_string(),
    }
}

fn dto(routes: Vec<RouteTemplateDto>) -> RouteReportDto {
    RouteReportDto {
        svc_code: "jobx-svr".to_string(),
        version_hash: "v1".to_string(),
        routes,
    }
}

fn ensure_id_worker() {
    idworker::setup_id_worker(IdWorkerConfig::default(), &None).expect("初始化 id worker");
}

#[tokio::test]
async fn 分组路径逐级创建且同名复用() {
    let Some(db) = connect().await else { return };
    ensure_id_worker();
    let tx = db.begin().await.unwrap();
    setup(&tx).await;

    let routes = vec![
        route("GET", "/svc/a/list", "外部服务路由/测试/资源A"),
        route("GET", "/svc/b/list", "外部服务路由/测试/资源B"),
        route("GET", "/svc/c/list", "外部服务路由/测试/资源A"),
    ];
    AdmRouteRegistrySvc::report_in_tx(&tx, dto(routes))
        .await
        .expect("上报应成功");

    let groups = adm_perm_group::Entity::find().all(&tx).await.unwrap();
    for name in ["外部服务路由", "测试", "资源A", "资源B"] {
        assert_eq!(
            groups.iter().filter(|group| group.name == name).count(),
            1,
            "分组 {name} 应当只创建一次"
        );
    }
    let test_group = groups.iter().find(|group| group.name == "测试").unwrap();
    for name in ["资源A", "资源B"] {
        let leaf = groups.iter().find(|group| group.name == name).unwrap();
        assert!(
            leaf.tree_code.starts_with(&test_group.tree_code),
            "资源 {name} 应挂在「测试」下面"
        );
    }

    let perms = adm_perm::Entity::find().all(&tx).await.unwrap();
    let leaf_a = groups.iter().find(|group| group.name == "资源A").unwrap();
    assert!(
        perms.iter().any(|perm| perm.group_id == leaf_a.id),
        "权限点应挂到叶子分组"
    );

    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn 重复上报幂等() {
    let Some(db) = connect().await else { return };
    ensure_id_worker();
    let tx = db.begin().await.unwrap();
    setup(&tx).await;

    let routes = vec![
        route("GET", "/svc/a/list", "外部服务路由/测试/资源A"),
        route("POST", "/svc/a", "外部服务路由/测试/资源A"),
    ];
    let first = AdmRouteRegistrySvc::report_in_tx(&tx, dto(routes.clone()))
        .await
        .expect("首次上报");
    assert_eq!(first.created, 2);
    let groups_once = adm_perm_group::Entity::find().all(&tx).await.unwrap().len();
    let perms_once = adm_perm::Entity::find().all(&tx).await.unwrap().len();
    let urns_once = adm_perm_urn::Entity::find().all(&tx).await.unwrap().len();

    let second = AdmRouteRegistrySvc::report_in_tx(&tx, dto(routes))
        .await
        .expect("重复上报");
    assert_eq!(second.created, 0);
    assert_eq!(second.unchanged, 2);
    assert_eq!(
        adm_perm_group::Entity::find().all(&tx).await.unwrap().len(),
        groups_once,
        "重复上报不得重复建分组"
    );
    assert_eq!(
        adm_perm::Entity::find().all(&tx).await.unwrap().len(),
        perms_once,
        "重复上报不得重复建权限点"
    );
    assert_eq!(
        adm_perm_urn::Entity::find().all(&tx).await.unwrap().len(),
        urns_once,
        "重复上报不得重复建 URN"
    );

    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn 人工改动的名称分组与启用状态不被覆盖() {
    let Some(db) = connect().await else { return };
    ensure_id_worker();
    let tx = db.begin().await.unwrap();
    setup(&tx).await;

    let routes = vec![route("GET", "/svc/a/list", "外部服务路由/测试/资源A")];
    AdmRouteRegistrySvc::report_in_tx(&tx, dto(routes.clone()))
        .await
        .expect("首次上报");

    let perm = adm_perm::Entity::find()
        .one(&tx)
        .await
        .unwrap()
        .expect("上报应创建权限点");
    let mut active: adm_perm::ActiveModel = perm.into();
    active.name = Set("人工改名".to_string());
    active.group_id = Set(1);
    active.enabled = Set(false);
    active.update(&tx).await.unwrap();

    let urn = adm_perm_urn::Entity::find()
        .one(&tx)
        .await
        .unwrap()
        .expect("上报应创建 URN");
    let mut active: adm_perm_urn::ActiveModel = urn.into();
    active.enabled = Set(false);
    active.manual_disabled = Set(true);
    active.update(&tx).await.unwrap();

    AdmRouteRegistrySvc::report_in_tx(&tx, dto(routes))
        .await
        .expect("再次上报");

    let perm = adm_perm::Entity::find()
        .one(&tx)
        .await
        .unwrap()
        .expect("权限点应保留");
    assert_eq!(perm.name, "人工改名", "人工改过的名称不得被上报覆盖");
    assert_eq!(perm.group_id, 1, "人工改过的分组归属不得被上报覆盖");
    assert!(!perm.enabled, "人工停用的权限点不得被上报启用");

    let urn = adm_perm_urn::Entity::find()
        .one(&tx)
        .await
        .unwrap()
        .expect("URN 应保留");
    assert!(!urn.enabled, "人工停用的 URN 不得被上报启用");
    assert!(urn.manual_disabled, "人工停用标记必须保留");

    tx.rollback().await.unwrap();
}
