-- 人员姓名不再脱敏：同步 adm_person.name 的列注释
--
-- 逻辑模型（model/adm-rs.ldm）中 person.name 已明确「列表与详情接口均回显原值」，
-- 列表 VO 的 name 也由 MaskedName 改回 String。数据库里一直存的是完整姓名，
-- 遮蔽只发生在响应序列化阶段，因此本迁移不改写任何行，只更新列注释，
-- 让已上线库与新建库（model/create-table-pgsql.sql）的描述保持一致。
--
-- 手机号、邮箱、身份证号仍按既有规则脱敏，列注释不变。

COMMENT ON COLUMN public.adm_person.name IS '姓名
人员的真实姓名；长度 200 是为了容纳少数民族长姓名（多个间隔号拼接）
姓名不脱敏：列表与详情接口均回显原值；脱敏只针对手机号、邮箱、身份证号
@len 1..=200';
