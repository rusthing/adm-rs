-- 「在线用户」的账号级同时在线数上限。
--
-- 背景：`adm_option.max_online_per_user` 是全局默认值，对每个账号一视同仁。
-- 但线上存在 `super` 这类被多台节点/容器共用凭证程序化登录的账号（实测 7 天
-- 186 次登录、来自 30 多个内网 IP），套用全局默认会让这些登录点互相顶号，
-- 管理员手工登录时也会被脚本踢掉。所以需要按账号单独放宽。
--
-- 判定顺序：先查本表；没有记录才回落到 `adm_option.max_online_per_user`。
-- 本表值同样 **0 = 不限制**，与全局口径一致。
--
-- 外键用 ON DELETE CASCADE：本表只是账号的附属配置，账号删掉配置就该跟着走，
-- 不该反过来挡住账号删除（与 adm_role_app_scope 等范围表同策略）。
--
-- 另外把全局默认从 3 调到 5。只改「还是上一版默认值 3」的行，已经有人手工
-- 调过的不覆盖。

create table if not exists adm_user_online_limit (
    id                   int8   not null,
    user_id              int8   not null,
    max_online_per_user  int8   not null,
    creater_id           int8   not null,
    create_ms            int8   not null,
    updater_id           int8   not null,
    update_ms            int8   not null,
    constraint pk_adm_user_online_limit primary key (id),
    constraint ak_user_id_adm_user_online_limit unique (user_id),
    constraint fk_user_id_adm_user_online_limit foreign key (user_id)
        references adm_user (id) on update restrict on delete cascade
);

comment on table adm_user_online_limit is
'账号级同时在线会话上限
覆盖 adm_option.max_online_per_user 的全局默认值；0 = 不限制';

comment on column adm_user_online_limit.user_id is
'账号 ID
关联 user；一个账号最多一条覆盖记录';

comment on column adm_user_online_limit.max_online_per_user is
'该账号同时在线会话数上限
0 = 不限制；超限顶掉该账号最早的会话';

-- 全局默认 3 → 5：只动仍是上一版默认值的行。
update adm_option
set value = '5',
    update_ms = (extract(epoch from now()) * 1000)::bigint
where code = 'max_online_per_user'
  and value = '3';
