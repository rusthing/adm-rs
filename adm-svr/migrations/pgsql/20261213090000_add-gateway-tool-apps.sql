-- 把网关后面的管理 / 调试界面登记到 uiam 桌面应用目录。
--
-- 这些工具都没有 adm 菜单树，统一使用 kind = 3（外部应用）：uiam 只按
-- home_url 打开，站内路径在桌面窗口的 iframe 中加载，不要求新增前端渲染器。
-- /rabbitmq-api 是 AMQP 协议端口、/v1 是 Consul HTTP API，不是可打开的页面，
-- 因此不登记；/uiam-web 是桌面宿主自身，也不重复建应用。
--
-- 无菜单应用不会从角色菜单授权推导可见性，必须写 adm_role_app_scope。
-- 这里只给平台管理员角色（role_id = 1）补默认可见范围，不向其他角色扩散；
-- 已有人工授权和后续在「角色管理 → 应用范围」中的调整不会被覆盖。
-- 全部语句按 code / (role_id, app_id) 幂等，可重复执行。

with tool(code, name, home_url, sort_order, remark) as (
    values
        ('consul',      'Consul',          '/consul/ui/',                          200, '服务注册、配置键与集群健康状态'),
        ('magic-api',   'Magic-API',       '/magic-api/magic/web/index.html',      210, '低代码接口脚本与同步接口管理'),
        ('adminer',     'Adminer',         '/adminer/',                            220, '数据库连接、表结构与数据管理'),
        ('redis-web',   'Redis Insight',   '/redis-web/',                          230, 'Redis 键值与实例状态管理'),
        ('dbx',         'DBX',             '/dbx/',                                240, '数据库管理与查询工具'),
        ('power-job',   'PowerJob',        '/power-job/',                          250, '分布式任务调度与执行管理'),
        ('rabbitmq',    'RabbitMQ',        '/rabbitmq/',                           260, '消息队列、交换机与队列管理'),
        ('node-red',    'Node-RED',        '/node-red/',                           270, '流程编排与设备接入调试'),
        ('amis-web',    'AMIS 编辑器',     '/amis-web/',                           280, 'AMIS 页面与可视化配置编辑'),
        ('unity',       'Unity 地图编辑器', '/unity/',                             290, 'Unity 地图场景编辑与预览')
)
insert into adm_app (
    id, code, name, client_type, kind, home_url, icon,
    sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms
)
select
    (select coalesce(max(id), 0) from adm_app)
        + row_number() over (order by tool.sort_order),
    tool.code,
    tool.name,
    1,
    3,
    tool.home_url,
    null,
    tool.sort_order,
    tool.remark,
    true,
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
from tool
where not exists (
    select 1 from adm_app app where app.code = tool.code
);

-- 与应用插入拆成两条语句：同一条语句里的多个数据修改 CTE 共享快照，
-- 后一条语句才能读到本次刚插入的应用。
with tool(code) as (
    values
        ('consul'), ('magic-api'), ('adminer'), ('redis-web'), ('dbx'),
        ('power-job'), ('rabbitmq'), ('node-red'), ('amis-web'), ('unity')
)
insert into adm_role_app_scope (
    id, role_id, app_id, creater_id, create_ms, updater_id, update_ms
)
select
    (select coalesce(max(id), 0) from adm_role_app_scope)
        + row_number() over (order by app.sort_order),
    1,
    app.id,
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
from adm_app app
join tool on tool.code = app.code
where app.kind = 3
  and app.enabled = true
  and not exists (
      select 1
      from adm_role_app_scope scope
      where scope.role_id = 1 and scope.app_id = app.id
  );
