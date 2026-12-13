-- 为多节点共用凭证的服务账号预置专属在线数上限。
--
-- 线上 `super`（user_id=2）被 30 多个节点/容器共用，7 天 186 次登录、
-- 30 分钟窗口峰值 13 次；统一套用全局默认 5 会让这些登录点互相顶号，
-- 管理员手工登录也会被脚本踢掉。预留到 30，覆盖峰值并留余量。
--
-- `system`（user_id=0）是内部系统账号，近 7 天没有走登录接口，但仍显式
-- 给一条配置，便于在「在线用户」页识别和调整，不必猜测「是不是继承了默认」。
--
-- 两个值都不是硬性规定：页面上行内「上限」按钮可直接改，改完立刻对下一次
-- 登录生效。语句按 user_id 幂等，已有配置不会被覆盖。

insert into adm_user_online_limit (id, user_id, max_online_per_user, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_user_online_limit),
       2, 30, 0, (extract(epoch from now()) * 1000)::bigint,
       0, (extract(epoch from now()) * 1000)::bigint
where not exists (select 1 from adm_user_online_limit where user_id = 2)
  and exists (select 1 from adm_user where id = 2);

insert into adm_user_online_limit (id, user_id, max_online_per_user, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_user_online_limit),
       0, 10, 0, (extract(epoch from now()) * 1000)::bigint,
       0, (extract(epoch from now()) * 1000)::bigint
where not exists (select 1 from adm_user_online_limit where user_id = 0)
  and exists (select 1 from adm_user where id = 0);
