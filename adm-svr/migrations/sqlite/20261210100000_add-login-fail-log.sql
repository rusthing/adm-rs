-- SQLite 本地/测试方言；语义与 pgsql 版一致。
-- SQLite 不支持 comment on / DO 块，外键 Restrict 直接写在建表语句中。

create table if not exists adm_login_fail_log (
    id                   integer              not null primary key,
    user_id              integer              null,
    login_account        text                 not null,
    fail_reason          text                 not null
        check (fail_reason in (
            'bad_credentials', 'locked', 'disabled', 'expired',
            'ambiguous_account', 'invalid_request', 'invalid_json',
            'internal_error', 'rejected'
        )),
    fail_detail          text                 null,
    login_ip             text                 not null,
    login_ms             integer              not null,
    creater_id           integer              not null,
    create_ms            integer              not null,
    updater_id           integer              not null,
    update_ms            integer              not null,
    foreign key (user_id) references adm_user (id)
        on delete restrict on update restrict
);

create index if not exists idx_adm_login_fail_log_login_ms
    on adm_login_fail_log (login_ms);
create index if not exists idx_adm_login_fail_log_user_id
    on adm_login_fail_log (user_id);
create index if not exists idx_adm_login_fail_log_login_ip
    on adm_login_fail_log (login_ip);

insert into adm_perm_urn (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    122,
    'GET:/adm/login-fail-log/search/page',
    1,
    '登录失败日志分页查询',
    0,
    cast(strftime('%s', 'now') as integer) * 1000,
    0,
    cast(strftime('%s', 'now') as integer) * 1000
where not exists (
    select 1 from adm_perm_urn where urn = 'GET:/adm/login-fail-log/search/page'
);
