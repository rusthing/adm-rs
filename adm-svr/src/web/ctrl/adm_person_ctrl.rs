use robotech::macros::ctrl;

/// # 人员（自然人）控制器（CRUD）
///
/// 路由前缀 `/adm/person`，21 个 CRUD 与检索接口全部由宏生成。
/// 批量接口（list / page / search 系）响应 `AdmPersonListVo`：姓名回显原值，
/// 手机号、邮箱、身份证号脱敏；单条与写接口不变。
#[ctrl(list_vo = AdmPersonListVo)]
struct AdmPersonCtrl;
