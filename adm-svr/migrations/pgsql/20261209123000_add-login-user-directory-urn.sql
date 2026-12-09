-- 登录日志页用户目录投影：挂到现有“登录日志-query”权限（perm_id=122）。
-- 不新增权限分组，也不给审计员额外授予用户/组织/人员模块权限。
insert into adm_perm_urn (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    122,
    'GET:/adm/login-log/user-directory',
    true,
    '登录日志用户目录',
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
where not exists (
    select 1 from adm_perm_urn where urn = 'GET:/adm/login-log/user-directory'
);
