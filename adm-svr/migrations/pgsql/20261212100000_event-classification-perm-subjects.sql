-- 事件分类/级别统一后的权限主体调整。
--
-- 权限分组名全局唯一，因此 msg/alarm 的同类主体必须带应用前缀。
-- 既有权限点只更新 subject，不换 ID；adm_perm_urn、adm_role_perm 和路由
-- registry 的 perm_id 引用因此全部保留。新增的两组权限授予角色 1、5，
-- 与它们此前拥有的消息类别/报警级别权限保持一致。
-- 本迁移可重复执行；菜单与路由仍由 perm-sync 对账。

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_group),
       '006001006', '消息事件级别', '报警中心注册的事件级别只读投影', true,
       0, 1797040800000, 0, 1797040800000
where not exists (select 1 from adm_perm_group where tree_code = '006001006');

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_group),
       '007002006', '报警事件分类', '按事件来源维护的业务分类树', true,
       0, 1797040800000, 0, 1797040800000
where not exists (select 1 from adm_perm_group where tree_code = '007002006');

update adm_perm_group set name = '消息事件分类', updater_id = 0, update_ms = 1797040800000
where tree_code = '006001002' and name <> '消息事件分类';
update adm_perm_group set name = '报警事件级别与效果', updater_id = 0, update_ms = 1797040800000
where tree_code = '007003' and name <> '报警事件级别与效果';
update adm_perm_group set name = '报警事件级别', updater_id = 0, update_ms = 1797040800000
where tree_code = '007003001' and name <> '报警事件级别';
update adm_perm_group set name = '报警事件级别效果', updater_id = 0, update_ms = 1797040800000
where tree_code = '007003003' and name <> '报警事件级别效果';
update adm_perm_group set name = '报警分级体系', updater_id = 0, update_ms = 1797040800000
where tree_code = '007003004' and name <> '报警分级体系';
update adm_perm_group set name = '报警分级体系效果', updater_id = 0, update_ms = 1797040800000
where tree_code = '007003005' and name <> '报警分级体系效果';

update adm_perm set subject = '消息事件分类', updater_id = 0, update_ms = 1797040800000
where subject = '消息类别';
update adm_perm set subject = '报警事件级别', updater_id = 0, update_ms = 1797040800000
where subject = '报警级别';
update adm_perm set subject = '报警事件级别效果', updater_id = 0, update_ms = 1797040800000
where subject = '报警级别效果';
update adm_perm set subject = '报警分级体系', updater_id = 0, update_ms = 1797040800000
where subject = '报警级别分组';
update adm_perm set subject = '报警分级体系效果', updater_id = 0, update_ms = 1797040800000
where subject = '报警级别分组效果';

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled,
     creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) from adm_perm) + v.rn,
       g.id, g.name, v.op, v.name, 10, null, true,
       0, 1797040800000, 0, 1797040800000
from (
    select row_number() over (order by tree_code, op) as rn, *
    from (values
        ('006001006', 'add', '新增消息事件级别'),
        ('006001006', 'del', '删除消息事件级别'),
        ('006001006', 'modify', '修改消息事件级别'),
        ('006001006', 'query', '查询消息事件级别'),
        ('006001006', 'sync', '同步消息事件级别'),
        ('007002006', 'add', '新增报警事件分类'),
        ('007002006', 'del', '删除报警事件分类'),
        ('007002006', 'modify', '修改报警事件分类'),
        ('007002006', 'query', '查询报警事件分类'),
        ('007002006', 'sync', '同步报警事件分类')
    ) as seed(tree_code, op, name)
) v
join adm_perm_group g on g.tree_code = v.tree_code
where not exists (
    select 1 from adm_perm p
    where p.subject = g.name and p.op_type_code = v.op
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) from adm_role_perm) +
           row_number() over (order by r.role_id, p.id),
       r.role_id, p.id, 0, 1797040800000, 0, 1797040800000
from (values (1), (5)) as r(role_id)
join adm_perm p on p.subject in ('消息事件级别', '报警事件分类')
where not exists (
    select 1 from adm_role_perm rp
    where rp.role_id = r.role_id and rp.perm_id = p.id
);
