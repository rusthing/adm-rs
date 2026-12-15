-- R11-F1: 新前端使用独立的强制基线写入路径。
-- 旧 adm 不注册这些路由；滚动发布或回滚落到旧副本时返回 404/405，
-- 不会把新增 expectedCredential* 字段忽略后执行旧的无基线写入。
-- 复用原「应用修改」权限 60，不新增权限点、不扩大角色绑定。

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
    (60, 'PUT:/adm/app/{id}/access/shared-v2', '保存应用共享凭证（强制写入基线）')
) as v(perm_id, urn, remark)
where not exists (select 1 from adm_perm_urn existing where existing.urn = v.urn);
