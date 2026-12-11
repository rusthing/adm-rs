-- SQLite 本地/测试方言；语义与 pgsql 版一致。
-- SQLite 不支持 comment on column，也没有 ALTER 的 IF NOT EXISTS，迁移由 sqlx 一次性执行。

alter table adm_login_log add column device_id integer null;
alter table adm_login_log add column client_type text null;
alter table adm_op_log add column login_log_id integer null;

-- 顶号键从 IP 改为设备：旧唯一索引留着，同 IP 的两台设备仍然只能有一条会话。
drop index if exists ak_user_id_and_login_ip_active_adm_login_log;

create unique index if not exists ak_user_id_and_device_id_active_adm_login_log
    on adm_login_log (user_id, device_id)
    where user_id is not null and device_id is not null and logout_ms is null;

create index if not exists idx_login_log_id_adm_op_log
    on adm_op_log (login_log_id);