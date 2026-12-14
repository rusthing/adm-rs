-- 桌面第三方应用访问认证：应用策略、共享凭证、个人凭证。
-- 秘密只保存 AES-GCM 等认证加密后的密文与 nonce；主密钥在部署侧，不入库。
-- 本迁移只新增表，不改写任何历史迁移；重复执行由 IF NOT EXISTS 保证安全。

create table if not exists adm_app_auth (
    id                      int8         not null,
    app_id                  int8         not null,
    adapter                 varchar(32)  not null default 'none',
    open_mode               varchar(16)  not null default 'iframe',
    personal_enabled        bool         not null default false,
    shared_enabled          bool         not null default false,
    allow_shared_fallback   bool         not null default false,
    config_json             text         null,
    credential_version      int8         not null default 0,
    last_test_status        varchar(16)  null,
    last_test_message       varchar(200) null,
    last_test_ms            int8         null,
    creater_id              int8         not null default 0,
    create_ms               int8         not null default 0,
    updater_id              int8         not null default 0,
    update_ms               int8         not null default 0,
    constraint pk_adm_app_auth primary key (id),
    constraint ak_app_id_adm_app_auth unique (app_id),
    constraint ck_adm_app_auth_adapter check (adapter in (
        'none', 'static-header', 'basic', 'bearer', 'consul-token',
        'node-red', 'dbx-session', 'adminer-form', 'powerjob-app',
        'magic-token', 'redis-insight'
    )),
    constraint ck_adm_app_auth_open_mode check (open_mode in ('iframe', 'external'))
);

comment on table adm_app_auth is
'桌面应用访问认证策略
每应用至多一条；只存非敏感策略和适配器参数，不存密码、token 或 Cookie。
personal_enabled/shared_enabled 决定可用凭证来源；allow_shared_fallback 决定个人凭证失效后是否允许静默回退共享。';

comment on column adm_app_auth.adapter is
'认证适配器类型：none/static-header/basic/bearer/consul-token/node-red/dbx-session/adminer-form/powerjob-app/magic-token/redis-insight';
comment on column adm_app_auth.open_mode is
'桌面打开方式：iframe-窗口内嵌；external-新标签页。Adminer 等禁止被嵌入的应用使用 external。';
comment on column adm_app_auth.config_json is
'适配器的非敏感 JSON 参数，如 header 名、Adminer driver/server/db、应用基路径；禁止写入秘密。';
comment on column adm_app_auth.credential_version is
'共享与个人凭证的全局变更代次摘要/递增版本；用于网关会话缓存失效，不代表秘密本身。';

create table if not exists adm_app_shared_credential (
    id                  int8         not null,
    app_id              int8         not null,
    username            varchar(200) null,
    secret_ciphertext   text         not null,
    secret_nonce        varchar(64)  not null,
    key_version         int4         not null default 1,
    credential_version  int8         not null default 1,
    enabled             bool         not null default true,
    last_test_status    varchar(16)  null,
    last_test_message   varchar(200) null,
    last_test_ms        int8         null,
    creater_id          int8         not null default 0,
    create_ms           int8         not null default 0,
    updater_id          int8         not null default 0,
    update_ms           int8         not null default 0,
    constraint pk_adm_app_shared_credential primary key (id),
    constraint ak_app_id_adm_app_shared_credential unique (app_id)
);

comment on table adm_app_shared_credential is
'应用共享服务凭证
每应用至多一套；username 可脱敏回显，secret_ciphertext/nonce 只供服务端解密，管理接口和目录永不返回。
所有能看到该应用的用户均可按应用策略使用，平台审计记录实际操作者，第三方上游只能看到共享主体。';

create table if not exists adm_user_app_credential (
    id                  int8         not null,
    app_id              int8         not null,
    user_id             int8         not null,
    username            varchar(200) null,
    secret_ciphertext   text         not null,
    secret_nonce        varchar(64)  not null,
    key_version         int4         not null default 1,
    credential_version  int8         not null default 1,
    enabled             bool         not null default true,
    last_test_status    varchar(16)  null,
    last_test_message   varchar(200) null,
    last_test_ms        int8         null,
    creater_id          int8         not null default 0,
    create_ms           int8         not null default 0,
    updater_id          int8         not null default 0,
    update_ms           int8         not null default 0,
    constraint pk_adm_user_app_credential primary key (id),
    constraint ak_app_id_and_user_id_adm_user_app_credential unique (app_id, user_id)
);

create index if not exists idx_user_id_adm_user_app_credential
    on adm_user_app_credential (user_id);

comment on table adm_user_app_credential is
'用户个人应用凭证
每个用户、每个应用至多一套，只能由本人管理；内部解析需再次校验应用可见性。
会话缓存必须按 user_id + app_id + credential_version 隔离，禁止跨用户复用。';

do $$
begin
    if not exists (select 1 from pg_constraint where conname = 'fk_app_id__from__adm_app_auth') then
        alter table adm_app_auth
            add constraint fk_app_id__from__adm_app_auth
            foreign key (app_id) references adm_app(id) on delete restrict on update restrict;
    end if;
    if not exists (select 1 from pg_constraint where conname = 'fk_app_id__from__adm_app_shared_credential') then
        alter table adm_app_shared_credential
            add constraint fk_app_id__from__adm_app_shared_credential
            foreign key (app_id) references adm_app(id) on delete restrict on update restrict;
    end if;
    if not exists (select 1 from pg_constraint where conname = 'fk_app_id__from__adm_user_app_credential') then
        alter table adm_user_app_credential
            add constraint fk_app_id__from__adm_user_app_credential
            foreign key (app_id) references adm_app(id) on delete restrict on update restrict;
    end if;
    if not exists (select 1 from pg_constraint where conname = 'fk_user_id__from__adm_user_app_credential') then
        alter table adm_user_app_credential
            add constraint fk_user_id__from__adm_user_app_credential
            foreign key (user_id) references adm_user(id) on delete restrict on update restrict;
    end if;
end $$;

-- 已上线的 8 个入口先记录为 iframe/none，不改变当前行为。
-- Adminer/Redis 尚未登记；后续重新加入时由单独迁移设置 external/适配器。
insert into adm_app_auth (
    id, app_id, adapter, open_mode, personal_enabled, shared_enabled,
    allow_shared_fallback, config_json, credential_version,
    creater_id, create_ms, updater_id, update_ms
)
select
    (select coalesce(max(id), 0) from adm_app_auth)
        + row_number() over (order by app.sort_order),
    app.id,
    'none',
    'iframe',
    false,
    false,
    false,
    null,
    0,
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
from adm_app app
where app.code in ('consul', 'magic-api', 'dbx', 'power-job', 'rabbitmq', 'node-red', 'amis-web', 'unity')
  and not exists (select 1 from adm_app_auth auth where auth.app_id = app.id);
