-- adm_user 加四个头像列（与 pgsql 版同义，MySQL 方言）
--
-- account_avatar：本系统上传的头像，存相对路径
--   `/oss-rs-svr/oss/file/preview/{refid}.{ext}`；为空表示没设。
-- wx_avatar / qq_avatar / dd_avatar：第三方登录带回来的头像 URL，原样保存、只做展示。
--
-- VARCHAR(500)：旧表 150 装不下新格式的路径与带签名参数的第三方 URL。
-- 列注释用 COMMENT 子句，MySQL 没有 comment on column。

alter table adm_user
    add column account_avatar VARCHAR(500) null comment '账号头像：本系统上传，存相对路径 /oss-rs-svr/oss/file/preview/{refid}.{ext}；为空回落到昵称首字',
    add column wx_avatar VARCHAR(500) null comment '微信头像：第三方头像 URL，原样保存，只做展示留存',
    add column qq_avatar VARCHAR(500) null comment 'QQ 头像：第三方头像 URL，原样保存',
    add column dd_avatar VARCHAR(500) null comment '钉钉头像：第三方头像 URL，原样保存';