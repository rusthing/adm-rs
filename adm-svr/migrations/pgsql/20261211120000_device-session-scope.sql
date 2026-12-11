-- 会话分组从登录 IP 改为设备标识：adm_login_log 增 device_id / client_type，adm_op_log 增 login_log_id
--
-- 背景：线上出口 NAT 下，同一用户的多台设备（电脑 + 手机）共用一个公网 IP，
-- 按 (user_id, login_ip) 顶号会把用户自己另一台设备的会话误杀。改成按客户端
-- 持久化的 device_id 分组后：
--   * 同一设备再登录只顶掉该设备自己的旧会话；
--   * 不同设备可以同时在线，登录 IP 退回纯审计字段；
--   * 老客户端不带 device_id 时不顶号，靠空闲超时与令牌绝对上限自然收敛。
--
-- 本文件是独立增量迁移，不修改已执行的建表脚本，避免破坏 _sqlx_migrations 的 checksum。

alter table adm_login_log add column if not exists device_id INT8 null;
alter table adm_login_log add column if not exists client_type VARCHAR(10) null;
alter table adm_op_log add column if not exists login_log_id INT8 null;

comment on column adm_login_log.device_id is
'设备标识
客户端首次登录由服务端签发（雪花 ID，19 位），之后每次登录随请求回传
只用于会话分组，不是凭证：同一用户同一设备再登录顶掉该设备的旧会话，不传则按多端并存处理
登录 IP 只做审计，不再参与顶号';

comment on column adm_login_log.client_type is
'客户端类型
web=浏览器，ios/android=移动客户端，pc=桌面客户端，other=其它
只用于审计、按端统计与后续按端策略；不参与顶号
@len 0..=10';

comment on column adm_op_log.login_log_id is
'登录会话ID
该操作所属的登录会话，对应 adm_login_log.id（网关注入的 X-Session-Id）
为空表示不经过网关的内部调用或免登录路由；不做外键，登录日志可归档清理';

-- 旧的同用户同 IP 唯一索引必须去掉：留着的话，同一 NAT 下的两台设备
-- 仍然只能有一条未结束会话，顶号条件改了也会被索引挡回去。
drop index if exists ak_user_id_and_login_ip_active_adm_login_log;

-- 只有同时具备 user_id 与 device_id 的未结束记录参与唯一约束。
-- 历史行 device_id 为空，被条件排除，不阻塞也不被误顶，等空闲超时自然结束。
create unique index if not exists ak_user_id_and_device_id_active_adm_login_log
    on adm_login_log (user_id, device_id)
    where user_id is not null and device_id is not null and logout_ms is null;

-- 按会话回看操作：给定 login_log_id 能直接拿到这次登录做过的所有写操作。
create index if not exists idx_login_log_id_adm_op_log
    on adm_op_log (login_log_id);

-- client_type 只认约定值，写错比写空更麻烦，直接拒绝。
-- not valid 只跳过历史行校验，新写入立即生效。
do $$
begin
    if not exists (
        select 1 from pg_constraint
        where conname = 'ck_adm_login_log_client_type'
          and conrelid = 'adm_login_log'::regclass
    ) then
        alter table adm_login_log
            add constraint ck_adm_login_log_client_type
            check (
                client_type is null
                or client_type in ('web', 'ios', 'android', 'pc', 'other')
            ) not valid;
    end if;
end $$;

-- 结束原因的语义随顶号键一起变：同一个 IP 不再构成顶号条件。
comment on column adm_login_log.logout_reason is
'会话结束原因
logout=主动登出，replaced=同用户同设备新登录顶号，timeout=空闲超时，revoked=改密等撤销，expired=超过令牌绝对有效期，migration=历史数据收敛
为空且 logout_ms 为空表示尚未结算';