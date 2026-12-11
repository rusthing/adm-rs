-- MySQL 预留方言：与 pgsql 版保持相同字段与索引语义。
-- 当前 adm 主要使用 PostgreSQL；时间戳仍由应用写入毫秒整数。
-- 迁移由 sqlx 一次性执行，不做 add column if not exists 兼容。

alter table adm_login_log add column device_id bigint null comment '设备标识：首次登录由服务端签发，只用于会话分组，不是凭证';
alter table adm_login_log add column client_type varchar(10) null comment '客户端类型：web/ios/android/pc/other，只做审计与统计，不参与顶号';
alter table adm_op_log add column login_log_id bigint null comment '登录会话ID：adm_login_log.id，来自网关注入的 X-Session-Id';

-- 旧索引在 MySQL 侧可能从未建立（20261209120000 只落了 pgsql/sqlite），先判存在再删。
set @has_old_index = (
    select count(*) from information_schema.statistics
    where table_schema = database()
      and table_name = 'adm_login_log'
      and index_name = 'ak_user_id_and_login_ip_active_adm_login_log'
);
set @drop_old = if(
    @has_old_index > 0,
    'alter table adm_login_log drop index ak_user_id_and_login_ip_active_adm_login_log',
    'do 0'
);
prepare stmt from @drop_old;
execute stmt;
deallocate prepare stmt;

-- MySQL 没有部分索引：用生成列把「未结束会话」压成 1，已结束压成 NULL，
-- 唯一索引对 NULL 不生效，等价于 pgsql 的 where logout_ms is null。
alter table adm_login_log
    add column active_flag tinyint generated always as (if(logout_ms is null, 1, null)) virtual;

create unique index ak_user_id_and_device_id_active_adm_login_log
    on adm_login_log (user_id, device_id, active_flag);

create index idx_login_log_id_adm_op_log on adm_op_log (login_log_id);

alter table adm_login_log
    add constraint ck_adm_login_log_client_type
    check (client_type is null or client_type in ('web', 'ios', 'android', 'pc', 'other'));