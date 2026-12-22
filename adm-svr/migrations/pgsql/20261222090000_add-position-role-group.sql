-- 岗位独立成角色分组：根分组「岗位」下的角色（含子分组）就是岗位。
--
-- 之前组织岗位任职（adm_org_user_role.role_id）可以从全部角色里选，岗位与
-- 权限角色（平台管理员 / 系统管理员 / 审计员……）混在一张下拉里，既容易误配，
-- 也无法在服务端判断「这是不是岗位」。现在约定：
--
--   * 角色分组「岗位」是岗位的唯一归属，其下（含子分组）的启用角色才是岗位；
--   * adm_org_user_role 写入时只接受「岗位」分组下的启用角色；
--   * 存量「部门主管」角色迁入「岗位」分组；若任何环境还没有该角色则补建，
--     优先沿用历史约定的 id 6（smw 的 subject.org-leader-role-id 默认指向它）。
--
-- 迁移可重复执行：分组按「根节点 + 名称」判存在，角色按名称判存在。

-- 1) 根分组「岗位」：不存在时追加为最后一个根节点（tree_code 取现有根 max+1）。
insert into adm_role_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_group),
       lpad(
           (
               select coalesce(max(tree_code::int), 0) + 1
                 from adm_role_group
                where tree_code ~ '^[0-9]{3}$'
           )::text,
           3,
           '0'
       ),
       '岗位',
       '岗位角色分组：该分组（含子分组）下的角色即岗位，组织岗位任职只能从这里选择',
       true,
       0,
       1797900000000,
       0,
       1797900000000
where not exists (
    select 1
      from adm_role_group
     where length(tree_code) = 3
       and name = '岗位'
);

-- 2) 存量「部门主管」角色迁入「岗位」分组；多个同名时优先 id 6。
--    目标分组里已经有「部门主管」时不再移动，避免撞 (group_id, name) 唯一键。
with position_group as (
    select id
      from adm_role_group
     where length(tree_code) = 3
       and name = '岗位'
     order by id
     limit 1
)
update adm_role r
   set group_id = pg.id,
       update_ms = 1797900000000
  from position_group pg
 where r.name = '部门主管'
   and r.group_id <> pg.id
   and r.id = (
       select r2.id
         from adm_role r2
        where r2.name = '部门主管'
        order by (r2.id = 6) desc, r2.id
        limit 1
   )
   and not exists (
       select 1
         from adm_role r3
        where r3.group_id = pg.id
          and r3.name = '部门主管'
   );

-- 3) 没有任何「部门主管」角色时补建：优先 id 6，已被占用则取 max(id)+1。
insert into adm_role
    (id, group_id, name, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select case
           when exists (select 1 from adm_role where id = 6)
           then (select coalesce(max(id), 0) + 1 from adm_role)
           else 6
       end,
       (select id
          from adm_role_group
         where length(tree_code) = 3
           and name = '岗位'
         order by id
         limit 1),
       '部门主管',
       10,
       '部门主管岗位：由组织岗位维护，流程 org_leader 按组织解析在岗人',
       true,
       0,
       1797900000000,
       0,
       1797900000000
where not exists (select 1 from adm_role where name = '部门主管')
  and exists (
      select 1
        from adm_role_group
       where length(tree_code) = 3
         and name = '岗位'
  );
