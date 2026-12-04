use robotech::macros::ctrl;

/// # 应用控制器（CRUD）
///
/// 路由前缀 `/adm/app`，21 个 CRUD 与检索接口全部由宏生成。
/// 只读的应用目录（`GET /adm/app/directory`）不在这里：`#[ctrl]` 宏会整模块
/// 引入 `Ro` / `CtrlError` / `AdmAppSvc` 等名字，手写处理器和它同处一个模块会
/// 撞名，见 [`adm_app_directory_ctrl`](crate::web::ctrl::adm_app_directory_ctrl)。
#[ctrl]
struct AdmAppCtrl;
