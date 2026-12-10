-- MySQL 预留方言：与 pgsql 版保持相同字段、索引与 Restrict 外键。
-- 当前 adm 主要使用 PostgreSQL；时间戳仍由应用写入毫秒整数。

create table if not exists adm_login_fail_log (
    id                   bigint               not null,
    user_id              bigint               null,
    login_account        varchar(50)          not null,
    fail_reason          varchar(32)          not null,
    fail_detail          varchar(255)         null,
    login_ip             varchar(45)          not null,
    login_ms             bigint               not null,
    creater_id           bigint               not null,
    create_ms            bigint               not null,
    updater_id           bigint               not null,
    update_ms            bigint               not null,
    primary key (id),
    constraint fk_user_id__from__adm_login_fail_log foreign key (user_id)
        references adm_user (id)
        on delete restrict on update restrict,
    constraint ck_adm_login_fail_log_reason check (fail_reason in (
        'bad_credentials', 'locked', 'disabled', 'expired',
        'ambiguous_account', 'invalid_request', 'invalid_json',
        'internal_error', 'rejected'
    )),
    key idx_adm_login_fail_log_login_ms (login_ms),
    key idx_adm_login_fail_log_user_id (user_id),
    key idx_adm_login_fail_log_login_ip (login_ip)
) engine=InnoDB default charset=utf8mb4 comment='登录失败日志；成功会话见 adm_login_log';

insert into adm_perm_urn (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    122,
    'GET:/adm/login-fail-log/search/page',
    true,
    '登录失败日志分页查询',
    0,
    round(unix_timestamp(now(3)) * 1000),
    0,
    round(unix_timestamp(now(3)) * 1000)
where not exists (
    select 1 from adm_perm_urn where urn = 'GET:/adm/login-fail-log/search/page'
);
