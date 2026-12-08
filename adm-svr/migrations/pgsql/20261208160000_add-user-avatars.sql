-- adm_user 加四个头像列：account_avatar + wx_avatar / qq_avatar / dd_avatar
--
-- 背景：旧 Java ADM 的 ADM_USER 表早就存着四个头像（ACCOUNT_AVATAR / WX_AVATAR /
-- QQ_AVATAR / DD_AVATAR），迁到 adm-rs 时这四列没跟着过来，账号头像就断了。
-- 四列语义分开：
--   · account_avatar：本系统上传的账号头像。值是本系统存储的相对路径
--     `/oss-rs-svr/oss/file/preview/{refid}.{ext}`，前端直接当 img 的 src 用；
--     网关按登录态放行，不额外签 URL。为空表示没设，界面回落到昵称/登录名首字。
--   · wx_avatar / qq_avatar / dd_avatar：微信、QQ、钉钉登录/绑定带回来的第三方头像
--     URL，原样保存、只做展示留存，不落本系统存储，也不参与账号头像的选择。
--
-- 为什么是 VARCHAR(500) 而不是 150（旧表长度）：旧值 150 够放 `/oss/obj/preview/{id}.{ext}`
-- 这种短路径，但新格式多了一层服务名前缀与 `/file/` 路径段；再算上第三方头像 URL 常带
-- 签名参数（微信的 wx.qlogo.cn、钉钉的 static-legacy.dingtalk.com 都可能上几百字符），
-- 150 会在同步时截断。500 覆盖两者且不浪费存储。
--
-- 四列都可空、无默认值：现存 5382 个账号里只有 14 个有头像，给默认值等于编造数据。
-- 不挂唯一约束：头像本来就可重复（同一张图可能被多个账号用）。
--
-- 用 if not exists：这四列已经用 psql 手工加到生产库、但 _sqlx_migrations 里不留记录，
-- 由新二进制启动时自己跑一次并写记录。带 if not exists 就不会因为「列已存在」把服务启崩，
-- 记录与二进制内嵌 SQL 的 checksum 也天然一致（手工插记录那种做法一旦 sha 对不上就 VersionMismatch）。

alter table adm_user add column if not exists account_avatar VARCHAR(500) null;
alter table adm_user add column if not exists wx_avatar VARCHAR(500) null;
alter table adm_user add column if not exists qq_avatar VARCHAR(500) null;
alter table adm_user add column if not exists dd_avatar VARCHAR(500) null;

comment on column adm_user.account_avatar is
'账号头像
本系统上传的头像，存相对路径 `/oss-rs-svr/oss/file/preview/{refid}.{ext}`
前端渲染时直接当 img 的 src 用（同源带 Cookie，网关按登录态放行）
为空表示没设头像，界面回落到昵称/登录名首字
@len 0..=500';

comment on column adm_user.wx_avatar is
'微信头像
微信登录/绑定带回来的第三方头像 URL，原样保存，不落本系统存储
只做展示留存，不参与账号头像的选择
@len 0..=500';

comment on column adm_user.qq_avatar is
'QQ 头像
QQ 登录/绑定带回来的第三方头像 URL，原样保存
@len 0..=500';

comment on column adm_user.dd_avatar is
'钉钉头像
钉钉登录/绑定带回来的第三方头像 URL，原样保存
@len 0..=500';