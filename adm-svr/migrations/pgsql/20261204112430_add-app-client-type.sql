-- 应用目录：adm_app 从「菜单树归属」扩成「应用定义」
--
-- 原来 adm_app 只回答「这棵菜单树属于哪个应用」，应用本身（叫什么、图标长什么样、
-- 点开去哪个地址）写死在 uiam 桌面的编译期清单里。改成 adm 定义、uiam 渲染之后，
-- 这三件事必须落到列上：
--   · client_type：端类型，1-web / 2-移动端 / 3-平板端 / 4-桌面客户端。
--     同一应用只归属一端，消费方（uiam 各端）按端拉取自己的目录。
--   · home_url：入口地址。站内路径（以 / 开头）或完整 http(s) 地址；
--     内置面板（uiam 自己的设置 / 接口 / 关于 / 生活）留空，由 uiam 按 code
--     匹配本地渲染器——地址属于 web 端的事，移动端不用它。
--   · icon：图标图片地址，为空时前端用名称首字兜底。
--
-- 三列都有默认值或可空，已有行（code='adm' 平台管理）不回填也能继续跑。

alter table adm_app add column client_type INT2 not null default 1;
alter table adm_app add column home_url VARCHAR(200) null;
alter table adm_app add column icon VARCHAR(200) null;

comment on column adm_app.client_type is
'端类型
1-web（默认）、2-移动端、3-平板端、4-桌面客户端；同一应用只归属一端，
消费方按端拉取应用目录，移动端 App 只消费自己那一端
@range 1..=4';

comment on column adm_app.home_url is
'入口地址
站内路径（以 / 开头，如 /syn-web/）或完整 http(s) 地址；内置面板可为空，
由前端按 code 匹配本地渲染器
@len 0..=200';

comment on column adm_app.icon is
'图标
图片地址（http(s) 或 / 开头的站内路径）；为空时前端用名称首字兜底
@len 0..=200';

-- 种子：把 uiam 桌面原来编译期写死的 14 个应用搬进 adm_app
--
-- code 直接沿用 uiam 的应用 id（gateway / msg / syn / ...）：前端按 code 匹配
-- 渲染器（内置组件 / 联邦远程模块），改 code 等于让那个应用在桌面上消失。
-- 'adm' 已存在（id=1，平台管理），复用该行补地址，不新增重复应用。
--
-- sort_order 按桌面上的使用顺序排，端类型全部为 1（web）：这四个内置面板
-- （settings / api / about / life）是 uiam 自己的窗口，仍属 web 端。

update adm_app
   set home_url    = '/adm-rs-web/',
       client_type = 1,
       remark      = '账号、角色、菜单与登录审计',
       updater_id  = 0,
       update_ms   = 1796380000
 where code = 'adm';

INSERT INTO public.adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (2, 'gateway', '网关配置', 1, NULL, NULL, 20, '网关配置的编辑、发布与回滚', true, 0, 1796380000, 0, 1796380000);
INSERT INTO public.adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (3, 'msg', '消息中心', 1, '/msg-web/', NULL, 30, '消息模板、通道与投递记录', true, 0, 1796380000, 0, 1796380000);
INSERT INTO public.adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4, 'alarm', '报警中心', 1, '/alarm-web/', NULL, 40, '报警规则、事件与处置记录', true, 0, 1796380000, 0, 1796380000);
INSERT INTO public.adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (5, 'dbz', '数据改变捕获器', 1, '/dbz-web/', NULL, 50, 'Debezium 连接器与同步位点', true, 0, 1796380000, 0, 1796380000);
INSERT INTO public.adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (6, 'syn', '同步控制台', 1, '/syn-web/', NULL, 60, '同步任务、试跑与投递记录', true, 0, 1796380000, 0, 1796380000);
INSERT INTO public.adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (7, 'dtw', '人员定位', 1, '/dtw-rs-web/', NULL, 70, '定位数据接入与报警联调', true, 0, 1796380000, 0, 1796380000);
INSERT INTO public.adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (8, 'dcc', '数据检查中心', 1, '/dcc-web/', NULL, 80, '检查项、树形分组、数据源与运行记录', true, 0, 1796380000, 0, 1796380000);
INSERT INTO public.adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (9, 'iec', '导入导出中心', 1, '/iec-web/', NULL, 90, 'CSV/Excel/JSON 导入、导出与运行记录', true, 0, 1796380000, 0, 1796380000);
INSERT INTO public.adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (10, 'jobx', '计划任务', 1, '/jobx-web/', NULL, 100, '周期任务的注册、日志与重放', true, 0, 1796380000, 0, 1796380000);
INSERT INTO public.adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (11, 'api', '接口速查', 1, NULL, NULL, 110, '系统对外提供的全部接口', true, 0, 1796380000, 0, 1796380000);
INSERT INTO public.adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (12, 'life', '生活', 1, NULL, NULL, 120, '天气、日历与时钟', true, 0, 1796380000, 0, 1796380000);
INSERT INTO public.adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (13, 'settings', '系统设置', 1, NULL, NULL, 130, '外观、操作者与桌面布局', true, 0, 1796380000, 0, 1796380000);
INSERT INTO public.adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (14, 'about', '关于 uiam', 1, NULL, NULL, 140, '版本、设计约束与生效路径', true, 0, 1796380000, 0, 1796380000);
