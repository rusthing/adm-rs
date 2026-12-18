-- 账号级会话双 TTL：硬上限 + 空闲超时。
--
-- 背景：会话有效期原先只有全局两项——adm_option.token_ttl_ms（令牌绝对上限，
-- 默认 12h）与 gatex [auth].session-idle-secs（空闲滑动超时，默认 30 分钟）。
-- 部分账号需要单独放宽或收紧（如共用凭证的程序化账号放宽、高敏感账号收紧），
-- 因此在 adm_user 上按账号覆盖，为空仍回落全局默认。
--
-- 判定顺序（签发时 adm 决定，写进 JWT）：
--   session_ttl_ms   为空/非法 -> 回落全局 token_ttl_ms
--   session_idle_ms  为空/非法 -> 回落全局 gatex session-idle-secs
--
-- 两列均可空：老账号不回填，行为与改造前完全一致。
-- 与 expire_ms 区分：expire_ms 是账号到期自动停用，这两列是单条会话的存活策略。

alter table adm_user add column if not exists session_ttl_ms  INT8 null;
alter table adm_user add column if not exists session_idle_ms INT8 null;

comment on column adm_user.session_ttl_ms is
'会话硬上限（毫秒）
该账号登录后令牌的绝对有效期；为空跟随全局 token_ttl_ms（默认 12h）
与 expire_ms 的区别：expire_ms 是账号到期停用，session_ttl_ms 是单条会话的存活上限
@unit ms';

comment on column adm_user.session_idle_ms is
'空闲超时（毫秒）
该账号多久不操作即掉线；为空跟随全局网关 session-idle-secs（默认 30 分钟）
@unit ms';

-- ============================================================================
-- 权限点：账号专属会话有效期
--
-- 新操作类型 session_ttl（复用「用户」主体，归用户-修改分组 3030）。
-- adm_perm 上有 (subject, op_type_code) 唯一约束，无法复用 modify，因此单列一个
-- 操作类型；同时放宽 adm_perm 的操作类型闭集 check，把 session_ttl 纳入允许集合。
-- 超管角色（role 1）默认持有该权限。
-- ============================================================================

-- 操作类型：会话有效期
insert into adm_op_type (id, code, name, sort_order, remark, creater_id, create_ms, updater_id, update_ms)
values (16, 'session_ttl', '会话有效期', 54, '按账号覆盖会话硬上限与空闲超时', 0, 1797579597000, 0, 1797579597000)
on conflict (id) do nothing;

-- 放宽操作类型闭集：纳入 session_ttl
alter table adm_perm drop constraint if exists ck_adm_perm_op_type;
alter table adm_perm add constraint ck_adm_perm_op_type
  check (op_type_code in ('query','add','modify','del','reorder','sync','reset_password','unlock','import','export','session_ttl'));

-- 权限点：用户-会话有效期
insert into adm_perm (id, group_id, subject, op_type_code, name, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms)
values (650, 3030, '用户', 'session_ttl', '会话有效期', 20, '按账号覆盖会话硬上限与空闲超时', true, 0, 1797579597000, 0, 1797579597000)
on conflict (id) do nothing;

-- 受控路径：PUT /adm/user/{id}/session-ttl
insert into adm_perm_urn (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
values (650, 650, 'PUT:/adm/user/{id}/session-ttl', true, null, 0, 1797579597000, 0, 1797579597000)
on conflict (id) do nothing;

-- 超管角色默认持有
insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
values (92366, 1, 650, 0, 1797579597000, 0, 1797579597000)
on conflict (id) do nothing;
