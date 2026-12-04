-- 路由访问策略声明 + 免授权白名单
--
-- 访问策略与白名单来自每个服务仓库的 config/route-policies/*.yaml，由 adm 导入，
-- 不再由服务启动自报。这里只加存储与快照需要的列/表。

alter table adm_route_registry
    add column access_policy varchar(20) not null default 'inherit';

comment on column adm_route_registry.access_policy is
'路由级访问策略
inherit=随网关实例默认；public=免认证；authn=只要求登录；authz=认证并查权限点；
deny=直接拒绝；api=机器身份通道（服务身份实现前拒绝）
@len 1..=20';

create table adm_authn_whitelist (
   id                INT8          not null,
   svc_code          VARCHAR(50)   not null,
   method            VARCHAR(10)   not null,
   url               VARCHAR(200)  not null,
   reason            VARCHAR(200)  not null,
   source            VARCHAR(20)   not null,
   enabled           boolean       not null default true,
   manual_disabled   boolean       not null default false,
   created_by        VARCHAR(50)   not null default 'system',
   created_ms        INT8          not null,
   reviewed_ms       INT8          not null,
   updated_ms        INT8          not null,
   constraint PK_ADM_AUTHN_WHITELIST primary key (id),
   constraint AK_SVC_METHOD_URL_ADM_AUTHN_WHITELIST unique (svc_code, method, url),
   constraint CK_ADM_AUTHN_WHITELIST_SOURCE check (source in ('auto', 'manual'))
);

comment on table adm_authn_whitelist is
'免授权白名单
命中后仍必须认证，只跳过权限点判定；匿名入口只能由路由声明 public';

comment on column adm_authn_whitelist.svc_code is
'服务编码
来自声明文件 service 字段';

comment on column adm_authn_whitelist.url is
'精确 URL
禁止前缀/参数通配，必须与真实请求路径完全一致
@len 1..=200';

comment on column adm_authn_whitelist.reason is
'免授权理由
必填，导入时校验
@len 1..=200';

comment on column adm_authn_whitelist.source is
'来源
auto=声明文件/规则推导；manual=人工维护';

comment on column adm_authn_whitelist.manual_disabled is
'人工停用
为 true 时后续导入不得自动重新启用';

create index idx_adm_authn_whitelist_svc on adm_authn_whitelist (svc_code);
create index idx_adm_authn_whitelist_reviewed on adm_authn_whitelist (reviewed_ms);
