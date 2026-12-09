-- 登录会话审计：结束原因、同用户同 IP 单活跃会话、操作日志时段查询索引
--
-- 本文件是独立增量迁移，不修改 20261109000000_create-table.sql 等已执行脚本，
-- 避免破坏 _sqlx_migrations 的 checksum。
--
-- 历史上 logout_ms IS NULL 同时可能表示“仍在线”“已超时”“改密/顶号后被吊销”。
-- 对同一 user_id + login_ip 的多条未结束记录，无法还原各自真实的最后活跃时间；
-- 这里只保留最新一条，其余以迁移执行时刻结束，并明确标记 migration。
-- 这是审计收敛值，不是精确登出时间。剩余的单条历史记录不在此处猜测结束时间，
-- 交由后续会话结算逻辑按 Redis 元数据或 token 绝对上限处理。

alter table adm_login_log add column if not exists logout_reason VARCHAR(20) null;

comment on column adm_login_log.logout_reason is
'会话结束原因
logout=主动登出，replaced=同用户同 IP 新登录顶号，timeout=空闲超时，revoked=改密等撤销，expired=超过令牌绝对有效期，migration=历史数据收敛
为空且 logout_ms 为空表示尚未结算';

-- 先收敛重复的未结束记录，再建部分唯一索引。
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
update adm_login_log l
set logout_ms = floor(extract(epoch from clock_timestamp()) * 1000)::int8,
    logout_reason = 'migration',
    updater_id = 0,
    update_ms = floor(extract(epoch from clock_timestamp()) * 1000)::int8
from ranked r
where l.id = r.id
  and r.rn > 1;

-- 并发登录的最终兜底：只有未结束记录参与唯一约束，历史已登出会话可无限重复。
create unique index if not exists ak_user_id_and_login_ip_active_adm_login_log
    on adm_login_log (user_id, login_ip)
    where user_id is not null and logout_ms is null;

create index if not exists idx_logout_ms_adm_login_log_active
    on adm_login_log (id)
    where logout_ms is null;

-- 右侧按用户 + 登录时段读取现有操作审计。
create index if not exists idx_user_id_and_create_ms_adm_op_log
    on adm_op_log (user_id, create_ms);

-- 约束使用 not valid，避免在未知历史脏数据上全表校验；新写入与更新立即生效。
-- 若历史 logout_reason 已存在非法值，not valid 不会阻塞迁移，后续清理后可 validate。
do $$
begin
    if not exists (
        select 1 from pg_constraint
        where conname = 'ck_adm_login_log_logout_reason'
          and conrelid = 'adm_login_log'::regclass
    ) then
        alter table adm_login_log
            add constraint ck_adm_login_log_logout_reason
            check (
                logout_reason is null
                or logout_reason in ('logout', 'replaced', 'timeout', 'revoked', 'expired', 'migration')
            ) not valid;
    end if;
end $$;
