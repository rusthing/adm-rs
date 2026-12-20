use robotech::macros::svc;

/// # 组织岗位任职服务
///
/// 纯框架 CRUD，无额外钩子：三元组 `(org_id, user_id, role_id)` 的合法性由数据库
/// 唯一键与三条外键约束保证，不需要在服务层再拼业务规则。
///
/// 这张表是 OA 审批人的事实源——`smw` 的 `org_leader` 解析器按组织树前缀查
/// 「本组织最近上级组织里担任该岗位的人」，因此写入口必须只允许「在岗的人」
/// 出现在这里，不在岗要删行，不要用 `enabled` 之类的软开关代替。
#[svc]
pub struct AdmOrgUserRoleSvc;
