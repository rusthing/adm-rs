-- 登录失败日志：与成功会话表 adm_login_log 分离。
-- 失败记录没有 jti / logout_ms，不参与顶号、超时结算和登录成功统计。
-- 本文件只做增量新增，不修改已执行的历史迁移。

create table if not exists adm_login_fail_log (
    id                   int8                 not null,
    user_id              int8                 null,
    login_account        varchar(50)          not null,
    fail_reason          varchar(32)          not null,
    fail_detail          varchar(255)         null,
    login_ip             varchar(45)          not null,
    login_ms             int8                 not null,
    creater_id           int8                 not null,
    create_ms            int8                 not null,
    updater_id           int8                 not null,
    update_ms            int8                 not null,
    constraint pk_adm_login_fail_log primary key (id),
    constraint fk_user_id__from__adm_login_fail_log foreign key (user_id)
        references adm_user (id)
        on delete restrict on update restrict
);

comment on table adm_login_fail_log is
'登录失败日志
记录未成功的登录尝试；成功会话见 adm_login_log';

comment on column adm_login_fail_log.id is
'主键
代理键，由框架生成（雪花 ID），业务层不需要关心取值';

comment on column adm_login_fail_log.user_id is
'已知用户 ID
账号不存在或请求无法解析时为空；关联用户，删除采用 Restrict';

comment on column adm_login_fail_log.login_account is
'登录账号标识
登录名 / 手机号 / 邮箱 / 证件号；只记录输入，不记录口令或口令摘要
@len 0..=50';

comment on column adm_login_fail_log.fail_reason is
'失败原因代码
bad_credentials=账号或口令错误，locked=锁定，disabled=停用，expired=过期，ambiguous_account=多账号歧义，invalid_request=参数校验失败，invalid_json=请求体无法解析，internal_error=系统异常，rejected=其他业务拒绝
@len 1..=32';

comment on column adm_login_fail_log.fail_detail is
'失败详情
仅保存面向用户的公开提示或校验信息，不含口令、口令摘要与服务端堆栈
@len 0..=255';

comment on column adm_login_fail_log.login_ip is
'登录 IP
IPv4 与 IPv6 都存，45 是 IPv6 带内嵌 IPv4 时的最长文本长度（如 ::ffff:192.168.1.10）
@len 1..=45
@check is_ip';

comment on column adm_login_fail_log.login_ms is
'登录尝试时间戳
@unit ms';

comment on column adm_login_fail_log.creater_id is
'创建人 ID
匿名登录失败固定写 0';

comment on column adm_login_fail_log.create_ms is
'创建时间戳
由框架在 insert 时写入服务端时间，不接受调用方传入
@unit ms';

comment on column adm_login_fail_log.updater_id is
'最后修改人 ID
失败日志只读，固定写 0';

comment on column adm_login_fail_log.update_ms is
'最后修改时间戳
由框架写入服务端时间；失败日志不允许修改
@unit ms';

create index if not exists idx_adm_login_fail_log_login_ms
    on adm_login_fail_log (login_ms);
create index if not exists idx_adm_login_fail_log_user_id
    on adm_login_fail_log (user_id);
create index if not exists idx_adm_login_fail_log_login_ip
    on adm_login_fail_log (login_ip);

do $$
begin
    if not exists (
        select 1 from pg_constraint
        where conname = 'ck_adm_login_fail_log_reason'
          and conrelid = 'adm_login_fail_log'::regclass
    ) then
        alter table adm_login_fail_log
            add constraint ck_adm_login_fail_log_reason
            check (fail_reason in (
                'bad_credentials', 'locked', 'disabled', 'expired',
                'ambiguous_account', 'invalid_request', 'invalid_json',
                'internal_error', 'rejected'
            ));
    end if;
end $$;

-- 失败日志 Tab 复用现有“登录日志查询”权限（最终 perm_id=122），
-- 不新增菜单、权限分组或 role_menu 绑定。
insert into adm_perm_urn (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    122,
    'GET:/adm/login-fail-log/search/page',
    true,
    '登录失败日志分页查询',
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
where not exists (
    select 1 from adm_perm_urn where urn = 'GET:/adm/login-fail-log/search/page'
);
