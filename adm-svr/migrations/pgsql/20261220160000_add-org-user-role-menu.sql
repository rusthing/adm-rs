-- 「组织岗位」维护页：组织 × 人 × 岗位。
--
-- 页面承接 /adm/org-user-role（权限点 001002005 组织岗位）。放在「组织与人员」
-- 目录下与组织管理 / 人员管理 / 用户管理并列：这一页本质上是组织的人事配置，
-- 不属于系统配置类。
--
-- 只给平台管理员、系统管理员、组织管理员、系统组：部门主管自己不需要维护
-- 任职关系，避免自审自批的配置被随手放开。
--
-- 菜单与授权都按「不存在才插」写，可重复执行；id 用 max(id)+1 动态分配，
-- 不与固定 id 的老迁移撞车。

insert into adm_menu
    (id, app_id, tree_code, code, name, path, component, link_type, icon,
     keep_alive, visible, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_menu),
       1, '002004', 'org-user-roles', '组织岗位', '/org-user-roles', 'org-user-roles', 1,
       'user-check', false, true,
       '某人在某组织担任某岗位；流程按此解析部门主管等审批人',
       true, 0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_menu where component = 'org-user-roles');

insert into adm_role_menu (id, menu_id, role_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) from adm_role_menu)
           + row_number() over (order by r.role_id),
       m.id, r.role_id, 0, 1797868800000, 0, 1797868800000
from adm_menu m
cross join (values (1), (2), (3), (5)) as r(role_id)
where m.component = 'org-user-roles'
  and not exists (
    select 1 from adm_role_menu rm where rm.menu_id = m.id and rm.role_id = r.role_id
  );
