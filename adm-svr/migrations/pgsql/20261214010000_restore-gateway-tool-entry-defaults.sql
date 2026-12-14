-- 恢复 Adminer / Redis Insight 桌面入口并补齐访问认证默认策略。
--
-- 20261213090000 曾登记这两个应用，随后 20261213095500 因打开方式和子路径
-- 问题删除入口；20261213133000 只给仍然存在的应用补 adm_app_auth，因此不会
-- 自动恢复它们。本迁移不修改两条历史迁移，只补齐当前期望状态：
--   · Adminer 使用 external，保留上游 X-Frame-Options: deny；
--   · Redis Insight 使用 none/iframe，入口与 RI_PROXY_PATH 统一为 /redisweb/；
--   · 仅恢复 role_id=1 的默认可见范围，不覆盖后续人工授权。
-- 已存在的应用不更新 home_url，避免覆盖管理员的人工调整；语句可重复执行。
-- 不写显式 BEGIN/COMMIT：SQLx 默认将整个迁移放在一个事务中执行。

with tool(code, name, home_url, sort_order, remark) as (
    values
        ('adminer',   'Adminer',       '/adminer/', 220, '数据库连接、表结构与数据管理'),
        ('redis-web', 'Redis Insight', '/redisweb/', 230, 'Redis 键值与实例状态管理')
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

insert into adm_role_app_scope (
    id, role_id, app_id, creater_id, create_ms, updater_id, update_ms
)
select
    (select coalesce(max(id), 0) from adm_role_app_scope)
        + row_number() over (order by app.sort_order, app.id),
    1,
    app.id,
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
from adm_app app
where app.code in ('adminer', 'redis-web')
  and exists (select 1 from adm_role role where role.id = 1)
  and not exists (
      select 1
      from adm_role_app_scope scope
      where scope.role_id = 1 and scope.app_id = app.id
  );

insert into adm_app_auth (
    id, app_id, adapter, open_mode, personal_enabled, shared_enabled,
    allow_shared_fallback, config_json, credential_version,
    creater_id, create_ms, updater_id, update_ms
)
select
    (select coalesce(max(id), 0) from adm_app_auth)
        + row_number() over (order by app.sort_order, app.id),
    app.id,
    'none',
    case app.code when 'adminer' then 'external' else 'iframe' end,
    false,
    false,
    false,
    null,
    0,
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
from adm_app app
where app.code in ('adminer', 'redis-web')
  and not exists (select 1 from adm_app_auth auth where auth.app_id = app.id);
