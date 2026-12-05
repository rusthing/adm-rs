-- 自报链路已整体删除：路由事实由各服务仓库的声明文件导入。
--
-- reported_template / version_hash 只服务于旧的「启动上报 + 版本摘要」流程，
-- 声明文件导入不再使用；保留空列只会让人误以为还有上报通路。

alter table adm_route_registry
    drop column if exists reported_template;

alter table adm_route_registry
    drop column if exists version_hash;

comment on table adm_route_registry is
'服务路由注册表
由声明文件 config/route-policies/*.yaml 导入，按 (svc_code, method, 路径形状) 登记；
URN 仍为 METHOD:服务内路径模板';

comment on column adm_route_registry.state is
'导入状态
active=本次声明文件覆盖；stale=本次声明文件里已消失';
