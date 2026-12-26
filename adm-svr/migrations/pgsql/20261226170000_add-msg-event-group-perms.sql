-- 消息中心新增「事件分组」页面与接口权限主体。
-- 与 msg/data/route.jsonl 的 006001007 权限组及 adm-rs/data 新权限点保持一致；
-- 平台管理员(1)、系统管理员(2)、系统组(5)默认授全 5 个权限点。
-- 本迁移可重复执行；ID 用 max(id)+row_number 动态分配，避免与固定种子冲突。

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_group),
       '006001007', '消息事件分组', '按事件来源维护消息中心事件分组，外部来源可注册', true,
       0, 1798300800000, 0, 1798300800000
where not exists (select 1 from adm_perm_group where tree_code = '006001007');

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled,
     creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) from adm_perm) + row_number() over (order by v.op),
       g.id, g.name, v.op, v.name, 10, null, true,
       0, 1798300800000, 0, 1798300800000
from (
    values
        ('add', '新增消息事件分组'),
        ('del', '删除消息事件分组'),
        ('modify', '修改消息事件分组'),
        ('query', '查询消息事件分组'),
        ('sync', '同步消息事件分组')
) as v(op, name)
join adm_perm_group g on g.tree_code = '006001007'
where not exists (
    select 1 from adm_perm p
    where p.subject = g.name and p.op_type_code = v.op
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) from adm_role_perm)
           + row_number() over (order by r.role_id, p.id),
       r.role_id, p.id, 0, 1798300800000, 0, 1798300800000
from (values (1), (2), (5)) as r(role_id)
join adm_perm p on p.subject = '消息事件分组'
where not exists (
    select 1 from adm_role_perm rp
    where rp.role_id = r.role_id and rp.perm_id = p.id
);

-- 菜单由 perm-sync 根据 msg/data/menu.jsonl 建行；本段对已存在的菜单幂等补角色授权。
insert into adm_role_menu
    (id, menu_id, role_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) from adm_role_menu)
           + row_number() over (order by r.role_id),
       m.id, r.role_id, 0, 1798300800000, 0, 1798300800000
from (values (1), (2), (5)) as r(role_id)
join adm_menu m on m.app_id = (select id from adm_app where code = 'msg')
                and m.code = 'event-group'
where not exists (
    select 1 from adm_role_menu rm
    where rm.menu_id = m.id and rm.role_id = r.role_id
);
