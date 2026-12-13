-- 同时在线数上限：两个运行期可调的选项。
--
-- 只补 adm_option 两行，不碰权限/菜单：分组、权限点、路由、菜单由 data/*.jsonl
-- 经 perm-sync 写入（唯一写入链路），迁移里再插一遍会生成第二份 id。
--
-- 默认值刻意区分：
--   * max_online_total = 0（不限制）——全局容量取决于部署规模，代码里猜一个数字
--     只会在业务高峰把整站登录挡死，必须由运维在「在线用户」页按实际容量设置；
--   * max_online_per_user = 3——超限只顶掉该账号最早的会话、不拒绝登录，
--     多设备用户不会被锁在门外，同时挡住单账号无限制挂机。
--
-- 语句按 code 幂等，可重复执行；已有的人工配置不会被覆盖。

insert into adm_option (id, code, name, value, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_option),
    'max_online_total',
    '全局同时在线会话上限',
    '0',
    '所有账号同时在线会话总数上限，0 = 不限制；超限拒绝新登录',
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
where not exists (select 1 from adm_option where code = 'max_online_total');

insert into adm_option (id, code, name, value, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_option),
    'max_online_per_user',
    '单账号同时在线会话上限',
    '3',
    '同一账号同时在线会话数上限，超限顶掉最早会话，0 = 不限制',
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
where not exists (select 1 from adm_option where code = 'max_online_per_user');
