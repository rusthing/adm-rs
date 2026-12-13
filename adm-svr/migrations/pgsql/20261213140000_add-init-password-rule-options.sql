-- 初始密码生成规则：六个运行期可调选项。
--
-- 用户明确选择把固定口令也放进 adm_option（页面可改、热生效），代价是能读
-- 选项的管理员能看到明文；页面文案里已注明这个取舍。
--
-- 按 code 幂等，已有的人工配置不覆盖。一次插入多行，id 用 row_number()
-- 生成，避免标量子查询 max(id)+1 在多行上取同一个值撞主键。

insert into adm_option (id, code, name, value, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) from adm_option) + row_number() over (order by x.code),
    x.code,
    x.name,
    x.value,
    x.remark,
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
from (
    values
        ('init_password_mode', '初始密码生成方式', 'fixed', '八种生成方式之一'),
        ('init_password_fixed', '固定初始口令', '123456', 'mode=fixed 时使用；页面中可见明文'),
        ('init_password_length', '随机初始口令长度', '10', 'mode=random 时生效，1~64'),
        ('init_password_charset', '随机初始口令字符集', 'alnum', 'digit/lower/upper/alpha/alnum/alnum_symbol'),
        ('init_password_suffix_len', '派生口令截取位数', '4', '派生截取位数 / 随机尾巴位数，0~32'),
        ('init_password_template', '自定义初始口令模板', '{name}{rand:4}', 'mode=template 时生效')
) as x(code, name, value, remark)
where not exists (select 1 from adm_option o where o.code = x.code);
