-- 补齐首批桌面工具的访问认证默认策略。
--
-- 20261213131000 只覆盖了当时已确认的 8 个应用；adminer 与 redis-web 在更早的
-- 20261213090000 已登记，不能依赖服务层的隐式回落：
--   · adminer 保留 X-Frame-Options: deny，已确认使用 external 新标签页；
--   · redis-web 当前无应用级登录，先使用 none/iframe，子路径由网关修复。
-- 已有人工配置不覆盖；迁移可重复执行。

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
