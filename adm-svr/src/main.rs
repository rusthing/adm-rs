use adm_svr::config::{AppConfig, setup_app_config};
use adm_svr::svc::{AdmDataScope, AdmLoginSessionSvc};
use adm_svr::utils::{setup_adm_config, setup_adm_option_cache, setup_adm_perm_registry};
// `db_migrate!` 展开后会用到 `anyhow!`，必须在调用点可见
use anyhow::anyhow;
use config::Value;
use robotech::app::setup_id_worker;
use robotech::db::setup_db_conn;
use robotech::macros::{bootstrap, db_migrate, log_call};
use robotech::redis::setup_redis_conn;
use robotech::web::setup_web_server;
use std::collections::HashMap;
use std::sync::Arc;

bootstrap!(AppConfig);

/// # 服务装配
///
/// `bootstrap!` 负责 CLI 解析、配置加载、信号管理与优雅退出，这里只按依赖顺序
/// 把各个连接器装配起来。配置热更新时本函数会被再次调用，`changed` 说明哪几段变了，
/// 各个 `setup_*` 自己判断要不要真的重建。
///
/// ## 参数
/// * `app_config` - 应用配置
/// * `changed` - 变更信息；`None` 表示首次启动
/// * `port` - 命令行指定的端口（覆盖配置文件）
/// * `old_pid` - 上一次运行的进程号（优雅重启时用于等待旧进程退出）
///
/// ## 返回值
/// * `Ok(())` - 装配完成
/// * `Err(anyhow::Error)` - 任一步装配失败
#[log_call]
async fn setup(
    app_config: &Arc<AppConfig>,
    changed: &Option<HashMap<String, Value>>,
    port: Option<u16>,
    old_pid: Option<u32>,
) -> Result<(), anyhow::Error> {
    // 免登录直接放行身份伪造，先校验再碰数据库。签名私钥不在这里校验：
    // 它可以是空的，选项缓存装配时会加载或自动生成（公钥随后打进日志）。
    adm_svr::config::validate_auth_config(app_config.as_ref()).map_err(|error| anyhow!(error))?;

    // 迁移必须先于建连：迁移自己按 db url 建一条独立连接
    // 最近一次新增/变更迁移：20261226170000_add-msg-event-group-perms.sql（消息事件分组权限）
    let db_url = app_config.db.get_url();
    db_migrate!(db_url);

    setup_app_config(app_config.as_ref().clone(), changed);
    setup_id_worker(app_config.id_worker.clone(), changed).await?;
    setup_redis_conn(app_config.redis.clone(), changed).await?;
    setup_db_conn(app_config.db.clone(), changed).await?;
    // 数据范围策略只需注册一次；热更新重复调用时忽略
    if robotech::dao::set_data_scope(AdmDataScope).is_err() {
        tracing::debug!("[adm] 数据范围策略已注册，跳过重复注册");
    }
    setup_adm_config(app_config.adm.clone(), changed).await?;
    // 选项缓存与权限点总表要查库，必须排在 setup_db_conn 之后；
    // 总表还依赖 app_config 里的 authz 模式（上面 setup_app_config 已就绪）
    setup_adm_option_cache(changed).await?;
    setup_adm_perm_registry(changed).await?;
    // 超时/过期会话结算：扫库补写 logout_ms，依赖数据库与 Redis（读最后活跃元数据），
    // 必须排在两个连接器之后。任务自带一次性标记，热更新重复调用不会重复启动。
    AdmLoginSessionSvc::spawn();
    // 启动时写一次快照，保证新启动的网关能读到；写失败只告警，不影响启动。
    // 权限数据只从各仓 `data/` 经 `perm-sync` 写入，启动阶段不导入、不写库。
    adm_svr::utils::publish_authz_snapshot("启动");
    setup_web_server(app_config.web.clone(), port, old_pid, changed).await?;

    Ok(())
}
