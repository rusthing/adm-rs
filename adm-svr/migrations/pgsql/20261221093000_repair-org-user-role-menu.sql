-- 「组织岗位」菜单在部分环境里已经存在，但是 enabled = false（早期人工/半成品数据建出来的行），
-- 而 20261220160000 只做「不存在才插入」，遇到这种行就跳过，结果前端页面发了、菜单不显示、
-- 直接访问 /org-user-roles 走 404。这里做幂等修复：把这一行拉回可用状态并补齐角色授权。
update adm_menu
   set enabled = true,
       visible = true,
       path = '/org-user-roles',
       component = 'org-user-roles',
       update_ms = 1797872400000
 where component = 'org-user-roles'
   and (enabled = false or visible = false or path <> '/org-user-roles');

insert into adm_role_menu (id, menu_id, role_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) from adm_role_menu)
           + row_number() over (order by r.role_id),
       m.id, r.role_id, 0, 1797872400000, 0, 1797872400000
from adm_menu m
cross join (values (1), (2), (3), (5)) as r(role_id)
where m.component = 'org-user-roles'
  and not exists (
    select 1 from adm_role_menu rm where rm.menu_id = m.id and rm.role_id = r.role_id
  );
