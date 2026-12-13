-- 「在线用户」页面的角色授权。
--
-- 为什么不在 migrations/pgsql 里：菜单、权限分组、权限点、URN 的唯一写入链路是
-- data/*.jsonl → perm-sync，而 perm-sync 给它们分配的是自增 id，数据文件里没有
-- 显式 id。迁移在 adm-svr 启动时执行，perm-sync 在那之后才跑——写进 pgsql 目录
-- 只会空跑一次并被 _sqlx_migrations 记为已应用，之后再补也没机会。因此本文件
-- 必须由运维在 perm-sync --apply 之后单独执行：
--
--   docker run --rm -i --network host -e PGPASSWORD=... postgres:17-alpine \
--     psql -h <host> -U <user> -d <db> -f 20261213_grant-online-user-roles.sql
--
-- 全部语句按 (role_id, menu_id) / (role_id, perm_id) 幂等，可重复执行，不覆盖
-- 之后在「角色管理」里做的人工调整。
--
-- id 用 `max(id) + row_number()` 生成：本表 id 无默认值，写成 `max(id)+1` 会让
-- 多行拿到同一个值直接撞主键。
--
-- 授权口径：
--   * 平台管理员(1)、系统组(5)：查询 + 强制下线 + 修改上限（全量）；
--   * 组织管理员(3)：查询 + 强制下线，不给「修改上限」——全局同时在线数是部署级
--     容量，只能由平台侧设定，组织管理员改了会影响整站登录。

-- 菜单：在线用户（004004）。父目录「审计日志」也需已授权，否则
-- prune_under_hidden_ancestors 会把这一行连同后代一起剔除，入口仍然不可见。
with target(role_id) as (values (1), (3), (5)),
picked as (
    select m.id as menu_id, t.role_id
    from adm_menu m
    cross join target t
    where m.app_id = 1
      and m.code = 'online-users'
      and not exists (
          select 1 from adm_role_menu rm
          where rm.role_id = t.role_id and rm.menu_id = m.id
      )
)
insert into adm_role_menu (id, menu_id, role_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) from adm_role_menu) + row_number() over (order by role_id),
       menu_id, role_id, 0, 1797069600000, 0, 1797069600000
from picked;

-- 权限：查询 + 强制下线 → 角色 1 / 3 / 5
with target(role_id) as (values (1), (3), (5)),
picked as (
    select p.id as perm_id, t.role_id
    from adm_perm p
    cross join target t
    where p.subject = '在线用户'
      and p.op_type_code in ('query', 'del')
      and not exists (
          select 1 from adm_role_perm rp
          where rp.role_id = t.role_id and rp.perm_id = p.id
      )
)
insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) from adm_role_perm) + row_number() over (order by role_id),
       role_id, perm_id, 0, 1797069600000, 0, 1797069600000
from picked;

-- 权限：修改上限 → 仅角色 1 / 5
with target(role_id) as (values (1), (5)),
picked as (
    select p.id as perm_id, t.role_id
    from adm_perm p
    cross join target t
    where p.subject = '在线用户'
      and p.op_type_code = 'modify'
      and not exists (
          select 1 from adm_role_perm rp
          where rp.role_id = t.role_id and rp.perm_id = p.id
      )
)
insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) from adm_role_perm) + row_number() over (order by role_id),
       role_id, perm_id, 0, 1797069600000, 0, 1797069600000
from picked;

-- 校验：正常应输出 3 / 6 / 2 / 0。
-- perm_missing 不为 0 说明 perm-sync 还没跑，或 data/*.jsonl 与库不一致。
select 'menu_granted' as item, count(*)::text as cnt
from adm_role_menu rm
join adm_menu m on m.id = rm.menu_id
where m.app_id = 1 and m.code = 'online-users'
union all
select 'perm_query_del_granted', count(*)::text
from adm_role_perm rp
join adm_perm p on p.id = rp.perm_id
where p.subject = '在线用户' and p.op_type_code in ('query', 'del')
union all
select 'perm_modify_granted', count(*)::text
from adm_role_perm rp
join adm_perm p on p.id = rp.perm_id
where p.subject = '在线用户' and p.op_type_code = 'modify'
union all
select 'perm_missing', count(*)::text
from adm_perm p
where p.subject = '在线用户'
  and not exists (select 1 from adm_role_perm rp where rp.perm_id = p.id);
