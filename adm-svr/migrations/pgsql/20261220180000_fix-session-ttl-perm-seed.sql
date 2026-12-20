-- 修 `20261218160000_add-user-session-ttl.sql` 的固定 id 缺陷。
--
-- 那个迁移用固定 `id = 650` 插「会话有效期（session_ttl）」权限点，且写成
-- `on conflict do nothing`。650 在全新库上已被「角色应用范围（query）」占用
-- （`20261210110000_add-role-app-scope-perms.sql` 写死 650-654），于是：
--   1. 会话有效期这一行被静默丢弃，权限树里少了这个操作；
--   2. 紧随其后的 `PUT:/adm/user/{id}/session-ttl` URN 仍然按 650 落库，
--      结果这条路由挂到了「角色应用范围」的 query 权限点上——
--      授予查询角色范围就等于授予改别人会话有效期。
-- 生产库只是恰好 650 就是会话有效期，属于侥幸，本次不改历史迁移（已上线、
-- 手工执行过），改为在这里补齐并纠正，任何库跑完都收敛到同一形态。
--
-- 三步都按语义幂等：权限点按 (subject, op_type_code) 判定、URN 按 urn 唯一键
-- 判定、角色绑定按 (role_id, perm_id) 判定，可重复执行。

-- 1) 缺就补权限点：用户 / session_ttl
insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled,
     creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm),
       (select id from adm_perm_group where tree_code = '001002003'),
       '用户', 'session_ttl', '会话有效期', 7,
       '修改账号的登录会话有效期', true,
       0, 1797868800000, 0, 1797868800000
where not exists (
    select 1 from adm_perm where subject = '用户' and op_type_code = 'session_ttl'
);

-- 2) URN 指向纠正：先补缺失行，再把挂错的指到正确权限点
insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       p.id, 'PUT:/adm/user/{id}/session-ttl', true, null,
       0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '用户' and p.op_type_code = 'session_ttl'
  and not exists (select 1 from adm_perm_urn where urn = 'PUT:/adm/user/{id}/session-ttl');

update adm_perm_urn u
set perm_id = p.id, updater_id = 0, update_ms = 1797868800000
from adm_perm p
where p.subject = '用户' and p.op_type_code = 'session_ttl'
  and u.urn = 'PUT:/adm/user/{id}/session-ttl'
  and u.perm_id <> p.id;

-- 3) 角色绑定：平台管理员、系统管理员、系统组。
--    刻意不给组织管理员：改会话有效期是安全策略动作，而重置口令是组织内日常
--    运维动作（组织管理员可做），两者授权口径不应简单对齐。
insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) from adm_role_perm)
           + row_number() over (order by r.role_id),
       r.role_id, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
cross join (values (1), (2), (5)) as r(role_id)
where p.subject = '用户' and p.op_type_code = 'session_ttl'
  and not exists (
      select 1 from adm_role_perm rp where rp.perm_id = p.id and rp.role_id = r.role_id
  );
