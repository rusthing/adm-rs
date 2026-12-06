-- 聚合应用：adm_app 加类型、adm_menu 加引用来源
--
-- 背景：应用原来只有一种——独立应用，菜单树就是它的路由表，一棵树对应一个前端壳。
-- 现在要多一种「聚合应用」（portal 型）：它自己不产出页面组件，菜单是拼装出来的——
-- 引用别的应用的某棵子树 / 某个目录，再配几条自定义内链、外链。用户在门户里看到入口，
-- 点下去跳到入口真正的归属应用里打开，页面不复制、只拼 URL。
--
-- 两列各管一件事：
--   · adm_app.kind：应用类型，1-独立应用（默认）/ 2-聚合应用。只这两个值。
--     独立应用的 kind 一旦被引用就不能改——引用行快照的是它的菜单，应用改性质等于把
--     这些入口的语义抽掉，所以改成 2 之前要先摘干净引用（服务端校验）。
--   · adm_menu.ref_menu_id：引用来源菜单 ID。非空即「引用行」：path / component /
--     link_type / icon / keep_alive 是从来源菜单快照下来的，写入时由服务端按来源强制
--     覆盖，调用方传值无效；name 与 tree_code 仍由本行自己决定，可以改名、可以重排。
--     引用深度固定为 1（来源必须属于独立应用且自身不是引用行），杜绝链式与环。
--
-- 为什么不做成 link_type = 4：引用是「这一行从哪来」的来源属性，不是链接的打开方式。
-- 混进 link_type 之后，前端 nav / menuRoutes / CommandPalette、后端 widgets 每一处
-- 判定都要多一个分支，而它们真正关心的只有「这个入口点下去要不要出壳」。
--
-- 两列都可空 / 有默认值，已有行不回填也能继续跑：所有现存应用都是独立应用（kind=1），
-- 所有现存菜单都是本体行（ref_menu_id 为空）。
--
-- 自引用与深度不做成 DB check 约束：本库的模型层（adm-rs.ldm / adm-rs-pgsql.pdm）
-- 从来不表达 check，建表脚本里也没有一条 check——业务规则统一写在列注释的 @check 里，
-- 由服务端在写入时校验（post /adm/menu/ref 同一事务内校验 + 快照）。
-- 这里只上 FK：来源被删时挡住删除（restrict），不级联——引用行是门户自己的配置，
-- 不能因为别人删菜单就跟着消失。

alter table adm_app add column kind INT2 not null default 1;
alter table adm_menu add column ref_menu_id INT8 null;

comment on column adm_app.kind is
'应用类型
1-独立应用（默认）：菜单树就是它的路由表，一棵树对应一个前端壳，页面组件在这一端注册
2-聚合应用：本身不产出页面组件，菜单由「引用其它应用的菜单」+「自定义内链/外链」拼装，
用户看到的是入口，点击后跳到入口所属的应用里去打开
@range 1..=2';

comment on column adm_menu.ref_menu_id is
'引用来源菜单 ID
非空即引用行：path / component / link_type / icon / keep_alive 是从来源菜单快照下来的，
写入时由服务端按来源强制覆盖，调用方传值无效；name 与 tree_code 仍由本行自己决定，可改名、可重排
引用深度固定为 1：来源菜单必须属于独立应用（kind = 1），且自身不是引用行，杜绝链式与环
目标可以是叶子，也可以是目录（component 为空）：目录用来在门户里保留分组层级，本身不产出路由
来源菜单停用、隐藏或删除时引用行不跟着动，由 perm-sync 与 /adm/auth/me 各自按来源过滤，
不让用户点进一个必然 404 的入口
@check ref_not_self';

-- FK 与其自动索引：与模型里的 Reference（Relationship_37 / Relationship_37_FK）对齐
create index Relationship_37_FK on adm_menu (ref_menu_id);

alter table adm_menu
   add constraint fk_ref_menu_id__from__adm_menu foreign key (ref_menu_id)
      references adm_menu (id)
      on delete restrict on update restrict;

-- 模型层不改：没有任何一行的语义在这条迁移里被重写。
-- 现存 14 个应用（adm / gateway / msg / ... ）全部是独立应用，kind 取默认值 1 即正确，
-- 不做种子 update；聚合应用由部署方在 adm 里现建（kind = 2 + 装配菜单）。