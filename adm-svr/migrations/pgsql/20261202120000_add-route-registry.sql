-- 服务路由注册表：服务启动/构建期上报真实路由，adm 负责与 adm_perm 对账。
--
-- 只记录「路由 ↔ 权限点」的映射与状态，不改 adm_perm 的 URN 格式：
--   URN 仍是 METHOD:/服务内路径模板，svc_code 只在本表与网关键里体现。
--
-- state 取值：
--   active            路由与权限点已对齐
--   pending_confirm   同一路径形状的模板变了，等人工确认后再生效
--   stale             本次上报里已消失的旧路由
create table adm_route_registry (
   id                   INT8                 not null,
   svc_code             VARCHAR(50)          not null,
   method               VARCHAR(10)          not null,
   route_shape          VARCHAR(200)         not null,
   path_template        VARCHAR(200)         not null,
   reported_template    VARCHAR(200)         null,
   perm_id              INT8                 null,
   state                VARCHAR(20)          not null,
   version_hash         VARCHAR(64)          not null,
   first_seen_ms        INT8                 not null,
   last_seen_ms         INT8                 not null,
   creater_id           INT8                 not null,
   create_ms            INT8                 not null,
   updater_id           INT8                 not null,
   update_ms            INT8                 not null,
   constraint PK_ADM_ROUTE_REGISTRY primary key (id),
   constraint AK_SVC_METHOD_SHAPE_ADM_ROUTE_REGISTRY unique (svc_code, method, route_shape)
);

comment on table adm_route_registry is
'服务路由注册表
服务上报的真实路由清单，按 (svc_code, method, 路径形状) 与 adm_perm 对账；URN 仍为 METHOD:服务内路径模板';

comment on column adm_route_registry.id is
'主键
代理键，由框架生成（雪花 ID）';

comment on column adm_route_registry.svc_code is
'服务编码
例如 jobx-svr；只在网关判定键与本表中出现，不进入 adm_perm.urn
@len 1..=50';

comment on column adm_route_registry.method is
'HTTP 方法
大写，例如 GET / POST / PUT / DELETE
@len 1..=10';

comment on column adm_route_registry.route_shape is
'路径形状
参数段归一成 {}，用于识别「同一形状、模板改名」的变更
@len 1..=200';

comment on column adm_route_registry.path_template is
'当前生效的路径模板
与 axum 注册一致，例如 /jobx/job/{id}
@len 1..=200';

comment on column adm_route_registry.reported_template is
'本次上报的路径模板
与 path_template 不同表示模板变更待确认，确认前不下发新模板
@len 0..=200';

comment on column adm_route_registry.perm_id is
'权限点 ID
关联 adm_perm.id；模板变更待确认期间仍指向旧权限点';

comment on column adm_route_registry.state is
'对账状态
active=已对齐，pending_confirm=模板变更待确认，stale=本次上报已消失
@len 1..=20';

comment on column adm_route_registry.version_hash is
'上报版本摘要
由服务对自身路由清单计算，用于快速判断清单是否变化
@len 0..=64';

comment on column adm_route_registry.first_seen_ms is
'首次发现时间（毫秒）';

comment on column adm_route_registry.last_seen_ms is
'最近一次上报时间（毫秒）';

create index idx_adm_route_registry_perm on adm_route_registry (perm_id);
create index idx_adm_route_registry_svc on adm_route_registry (svc_code);
