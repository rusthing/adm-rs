//! # 认证相关的业务编码
//!
//! 与框架的 `RO_CODE_WARNING_*`（`RTW` 前缀，框架级语义）区分开：这里是 adm 的
//! **业务**编码，前缀 `ADM`。前端拿 `Ro.code` 判分支比拿 `msg` 字符串稳。
//!
//! 登录失败这类结果走 `Ro::warn` + 对应编码（HTTP 200），不用 4xx：
//! 框架的 `CtrlError` 只有「参数校验 / 找不到 / 运行时」三档，把「口令不对」塞进
//! 参数校验会变成「参数校验错误 -> 账号或密码错误」，前端也得靠字符串匹配。

/// 账号或口令不正确
///
/// 「账号不存在」与「口令错误」共用这一个编码：分开会让攻击者能枚举出哪些
/// 账号存在。
pub const ADM_CODE_LOGIN_FAILED: &str = "ADM00001";

/// 账号已被锁定（连续口令错误触发，或管理员尚未解锁）
pub const ADM_CODE_ACCOUNT_LOCKED: &str = "ADM00002";

/// 账号已停用（`enabled=false`）
pub const ADM_CODE_ACCOUNT_DISABLED: &str = "ADM00003";

/// 账号已过期（`expire_ms` 已到）
pub const ADM_CODE_ACCOUNT_EXPIRED: &str = "ADM00004";

/// 令牌无效（签名不对、已过期、已登出）
pub const ADM_CODE_TOKEN_INVALID: &str = "ADM00005";

/// 登录标识不唯一（同一个串同时命中多个账号的不同列）
pub const ADM_CODE_ACCOUNT_AMBIGUOUS: &str = "ADM00006";

/// 高危操作二次确认：口令不正确
///
/// 与登录失败 [`ADM_CODE_LOGIN_FAILED`] **分开**：调用方需要明确区分
/// 「口令输错」和「当前用户不可用」，且这条路径不参与登录失败计数与锁定。
pub const ADM_CODE_VERIFY_PASSWORD_FAILED: &str = "ADM00007";

/// 高危操作二次确认：错误尝试过于频繁（短时间窗口内超过阈值）
///
/// 这是频控命中，不是口令正确性结果。调用方看到它应当暂停重试并提示用户
/// 稍后再试，而不是继续试口令。
pub const ADM_CODE_VERIFY_PASSWORD_RATE_LIMITED: &str = "ADM00008";

/// 高危操作二次确认：当前用户不可用
///
/// 覆盖用户不存在、已停用、已锁定、已过期。与 [`ADM_CODE_VERIFY_PASSWORD_FAILED`]
/// 区分，方便调用方提示「换口令」还是「找管理员」。
pub const ADM_CODE_VERIFY_PASSWORD_USER_UNAVAILABLE: &str = "ADM00009";

/// 无权限：当前用户的角色没有这个接口的权限点（`authz = "enforce"` 时返回，HTTP 403）
///
/// 与 [`ADM_CODE_TOKEN_INVALID`] 分开：401 是「不知道你是谁」，403 是「知道你是谁，
/// 但你不能做这件事」。前端据此跳登录页还是提示联系管理员。
pub const ADM_CODE_FORBIDDEN: &str = "ADM00011";

/// 全局同时在线会话数已达上限，拒绝本次登录
///
/// 与 [`ADM_CODE_ACCOUNT_LOCKED`] 分开：账号本身没问题，是**整站容量**满了。
/// 前端应提示「稍后再试」而不是「联系管理员解锁」，运维看到这个码才该去扩容或
/// 调 `adm_option.max_online_total`。
pub const ADM_CODE_ONLINE_LIMIT_REACHED: &str = "ADM00012";

/// 高危操作审核口令二次确认：当前用户尚未设置审核口令
///
/// **保留但不再返回**：审核口令为空时服务端会回退校验登录口令，不再把
/// 「未设置」当作失败。常量留着只为兼容仍按此码判分支的旧前端（那些分支成了
/// 死代码，不会命中），新代码不要再用。
#[deprecated(note = "审核口令为空时已回退校验登录口令，该编码不再返回")]
pub const ADM_CODE_VERIFY_AUDIT_PASSWORD_NOT_SET: &str = "ADM00010";
