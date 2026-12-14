-- 应用访问认证管理 URN。
-- 复用「应用」现有查询权限 58 与修改权限 60，不新增权限点/分组。
-- 个人凭证 /adm/my/app-access 只要求登录，由本人 user_id 限定，不挂管理权限。

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) from adm_perm_urn)
        + row_number() over (order by v.urn),
    v.perm_id,
    v.urn,
    true,
    v.remark,
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
from (values
    (58, 'GET:/adm/app/{id}/access', '查询应用访问认证状态'),
    (60, 'PUT:/adm/app/{id}/access/config', '修改应用访问认证策略'),
    (60, 'PUT:/adm/app/{id}/access/shared', '保存应用共享凭证')
) as v(perm_id, urn, remark)
where not exists (select 1 from adm_perm_urn existing where existing.urn = v.urn);

-- role 1/5 已在历史迁移中拥有全部应用权限；role 2 是否可管理由现有授权矩阵决定，
-- 本迁移不擅自新增角色绑定，避免扩大系统管理员权限。
