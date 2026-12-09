-- SQLite 本地/测试方言；语义与 pgsql 版一致。
-- SQLite 不支持 comment on column，也不支持 DO 块 / NOT VALID CHECK。

alter table adm_login_log add column logout_reason TEXT null;

with ranked as (
    select id,
           row_number() over (
               partition by user_id, login_ip
               order by login_ms desc, id desc
           ) as rn
    from adm_login_log
    where user_id is not null
      and logout_ms is null
)
update adm_login_log
set logout_ms = cast(strftime('%s', 'now') as integer) * 1000,
    logout_reason = 'migration',
    updater_id = 0,
    update_ms = cast(strftime('%s', 'now') as integer) * 1000
where id in (select id from ranked where rn > 1);

create unique index if not exists ak_user_id_and_login_ip_active_adm_login_log
    on adm_login_log (user_id, login_ip)
    where user_id is not null and logout_ms is null;

create index if not exists idx_logout_ms_adm_login_log_active
    on adm_login_log (id)
    where logout_ms is null;

create index if not exists idx_user_id_and_create_ms_adm_op_log
    on adm_op_log (user_id, create_ms);
