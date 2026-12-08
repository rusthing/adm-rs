-- adm_user 加四个头像列（与 pgsql 版同义，SQLite 方言）
--
-- account_avatar：本系统上传的头像，存相对路径
--   `/oss-rs-svr/oss/file/preview/{refid}.{ext}`；为空表示没设。
-- wx_avatar / qq_avatar / dd_avatar：第三方登录带回来的头像 URL，原样保存、只做展示。
--
-- SQLite 不支持给已有表批量 add column 的 COMMENT，也没有 comment on column；
-- 列语义写在模型层（adm-rs.ldm / adm-rs-pgsql.pdm）与 pgsql 脚本里，这里只管形状。

alter table adm_user add column account_avatar TEXT null;
alter table adm_user add column wx_avatar TEXT null;
alter table adm_user add column qq_avatar TEXT null;
alter table adm_user add column dd_avatar TEXT null;