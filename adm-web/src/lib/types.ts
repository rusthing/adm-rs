import type { AdmMenuContract, Authz as SharedAuthz } from "@/lib/adm-contract";
import type { PageRx } from "@/lib/api-types";

export type {
  RoResult,
  Ro,
  PageRx,
  TreeDeletePreviewItem,
  TreeDeletePreview,
  QueryValue,
  PageQuery,
  FormValues,
} from "@/lib/api-types";

export interface AdmLoginVo {
  token: string;
  tokenType: string;
  expireMs: string;
  userId: string;
  name: string;
  nickName?: string;
  /** 账号头像相对路径，形如 `/oss-rs-svr/oss/file/preview/{refid}.png`；空表示没设 */
  accountAvatar?: string;
  loginPswdDefault: boolean;
  /** 当前账号是否已设置审核口令 */
  auditPswdSet: boolean;
  loginLogId: string;
}

export interface AdmLogoutVo {
  logoutMs: string;
  loginLogId: string;
}

/** 审核口令校验实际使用的口令类型：`audit` = 审核口令，`login` = 回退登录口令。 */
export type AdmVerifyPswdKind = "audit" | "login";

/** `POST /adm/auth/verify-audit-password` 的响应体，仅用于提示文案。 */
export interface AdmVerifyAuditPasswordVo {
  pswdKind: AdmVerifyPswdKind;
}

export interface AuditFields {
  createrId: string;
  createMs: string;
  updaterId: string;
  updateMs: string;
}

export interface AdmUserVo extends AuditFields {
  id: string;
  personId?: string;
  /** 用户编码类型 ID（关联用户编码类型：工号 / 学号） */
  codeTypeId?: string;
  /** 编码：工号 / 学号等业务编号，(codeTypeId, code) 唯一 */
  code?: string;
  name: string;
  nickName?: string;
  /** 账号头像（本系统上传）：`/oss-rs-svr/oss/file/preview/{refid}.{ext}` */
  accountAvatar?: string;
  /** 微信头像（第三方登录带回，原样展示） */
  wxAvatar?: string;
  /** QQ 头像 */
  qqAvatar?: string;
  /** 钉钉头像 */
  ddAvatar?: string;
  mobile?: string;
  mobileVerified: boolean;
  email?: string;
  emailVerified: boolean;
  idCard?: string;
  realName?: string;
  realNameVerified: boolean;
  expireMs?: string;
  /** 会话硬上限（毫秒）；为空跟随全局默认 12h */
  sessionTtlMs?: string;
  /** 空闲超时（毫秒）；为空跟随全局默认 30 分钟 */
  sessionIdleMs?: string;
  locked: boolean;
  failCount: number;
  lockUntilMs?: string;
  lastLoginMs?: string;
  remark?: string;
  enabled: boolean;
}

export interface AdmRoleVo extends AuditFields {
  id: string;
  groupId: string;
  name: string;
  sortOrder: number;
  remark?: string;
  enabled: boolean;
}

export interface AdmRoleGroupVo extends AuditFields {
  id: string;
  treeCode: string;
  name: string;
  remark?: string;
  enabled: boolean;
}

export interface AdmPermGroupVo extends AuditFields {
  id: string;
  treeCode: string;
  name: string;
  remark?: string;
  enabled: boolean;
}

export type AdmMenuVo = AdmMenuContract & Partial<AuditFields> & {
  /** 引用来源菜单编码；仅 adm 管理页使用。 */
  refMenuCode?: string;
};

/**
 * 一次批量装配的结果：`imported / skipped` 是 u64，服务端按字符串下发以免精度丢失。
 * `skippedItems` 逐条给「源菜单名：原因」，`unbind` 是装配后没绑任何 perm 的入口名。
 */
export interface AdmMenuRefImportVo {
  imported: string;
  skipped: string;
  skippedItems: string[];
  unbind: string[];
}

/** 一次按行纠偏的结果：扫了几行、改了几行、因来源不可用停用了几行。 */
export interface AdmMenuRefResyncVo {
  checked: string;
  updated: string;
  disabled: string;
}

export interface AdmPermUrnItem {
  id: string;
  urn: string;
  enabled: boolean;
  remark?: string;
}

export interface AdmPermVo extends AuditFields {
  id: string;
  groupId: string;
  /** 权限作用的业务对象，直接存中文名（人员 / 组织 / 用户 / 角色 / 菜单 ...） */
  subject: string;
  opTypeCode: string;
  name: string;
  /** 一条权限可以挂多条 URN，URN 全局唯一（1:1 权限） */
  urns: string[];
  /** URN 明细（含逐条启用状态），供编辑页渲染开关 */
  urnItems: AdmPermUrnItem[];
  sortOrder: number;
  remark?: string;
  enabled: boolean;
}

export interface AdmOrgTypeVo extends AuditFields {
  id: string;
  code: string;
  name: string;
  sortOrder: number;
  remark?: string;
  enabled: boolean;
}

export interface AdmOrgVo extends AuditFields {
  id: string;
  code?: string;
  treeCode: string;
  name: string;
  /** 从根到当前的名称拼接（`集团.分厂.车间`），唯一，用于展示与模糊搜索 */
  fullName?: string;
  orgTypeId?: string;
  remark?: string;
  enabled: boolean;
}

export interface AdmUserCodeTypeVo extends AuditFields {
  id: string;
  name: string;
  sortOrder: number;
  remark?: string;
  enabled: boolean;
}

export interface AdmPersonTagTypeVo extends AuditFields {
  id: string;
  code: string;
  name: string;
  sortOrder: number;
  remark?: string;
  enabled: boolean;
}

export interface AdmPersonTypeVo extends AuditFields {
  id: string;
  code: string;
  name: string;
  value: number;
  remark?: string;
  enabled: boolean;
}

export interface AdmPersonVo extends AuditFields {
  id: string;
  personType?: number;
  /** 人员标签：`|标签A|标签B|`，空值为无标签 */
  tags?: string | null;
  name: string;
  namePinyinAbbr?: string;
  namePinyinFull?: string;
  namePinyinCustom: boolean;
  mobile?: string;
  email?: string;
  idCard?: string;
  remark?: string;
  enabled: boolean;
}

export interface AdmRealmVo extends AuditFields {
  id: string;
  code: string;
  name: string;
  sortOrder: number;
  remark?: string;
  enabled: boolean;
}

export interface AdmAppVo extends AuditFields {
  id: string;
  code: string;
  name: string;
  /** 端类型：1-web、2-移动端、3-平板端、4-桌面客户端（`adm-api/src/dic/client_type.rs`） */
  clientType: number;
  /** 应用类型：1 独立应用（菜单即路由表）/ 2 聚合应用（菜单由引用行拼装） */
  kind: number;
  /** 入口地址；内置面板为 null，由前端按 code 匹配渲染器 */
  homeUrl?: string;
  /** 图标地址；为空时桌面用名称首字兜底 */
  icon?: string;
  /** 联邦远程模块坐标：三者同时有值时 uiam 按 module federation 动态加载，否则按 homeUrl 打开 */
  remoteName?: string;
  remoteModule?: string;
  remoteEntry?: string;
  sortOrder: number;
  remark?: string;
  enabled: boolean;
}

/** 应用访问认证状态；只包含用户名与测试状态，不包含密码/token/密文。 */
export interface AdmAppAuthStatusVo {
  appId: string;
  appCode: string;
  adapter: string;
  openMode: string;
  personalEnabled: boolean;
  sharedEnabled: boolean;
  allowSharedFallback: boolean;
  configJson?: string;
  sharedConfigured: boolean;
  sharedUsername?: string;
  sharedLastTestStatus?: string;
  sharedLastTestMessage?: string;
  sharedLastTestMs?: string;
  personalConfigured: boolean;
  personalUsername?: string;
  personalLastTestStatus?: string;
  personalLastTestMessage?: string;
  personalLastTestMs?: string;
  /** 全局策略代次，用于网关缓存失效；不是凭证行乐观锁。 */
  credentialVersion: string;
  /** 新 adm 必返；旧 adm 缺失时写入端必须阻止写入，不能补成 "0"。 */
  sharedCredentialId?: string;
  sharedCredentialVersion?: string;
  personalCredentialId?: string;
  personalCredentialVersion?: string;
}

export interface AdmAppAuthConfigInput {
  adapter: string;
  openMode: string;
  personalEnabled: boolean;
  sharedEnabled: boolean;
  allowSharedFallback: boolean;
  configJson: string | null;
}

export interface AdmSharedCredentialInput {
  username: string | null;
  /** 留空表示保留原秘密；清除必须显式传 clearSecret。 */
  secret?: string;
  /** 页面读取到的凭证行 ID/版本，用于拒绝旧页面覆盖并发修改。 */
  expectedCredentialId: string;
  expectedCredentialVersion: string;
  clearSecret?: boolean;
  /** 审核口令 SM3 摘要；服务端在保存/清除前独立校验。 */
  auditPswd: string;
}

export interface AdmOpTypeVo extends AuditFields {
  id: string;
  code: string;
  name: string;
  sortOrder: number;
  remark?: string;
}

export interface AdmRoleUserVo extends AuditFields {
  id: string;
  userId: string;
  roleId: string;
  /** 生效组织；为空表示全局角色绑定（不限组织），非空表示仅在该组织及其子树内生效 */
  orgId?: string | null;
}

export interface AdmRoleMenuVo extends AuditFields {
  id: string;
  menuId: string;
  roleId: string;
}

/** 角色 ↔ 无菜单应用的手工可见绑定（adm_role_app_scope）；菜单应用由角色菜单授权推导。 */
export interface AdmRoleAppScopeVo extends AuditFields {
  id: string;
  roleId: string;
  appId: string;
}

export interface AdmRolePermVo extends AuditFields {
  id: string;
  roleId: string;
  permId: string;
}

/** 领域 ↔ 组织 绑定（adm_realm_org）：领域只决定「哪些组织属于该域」，组织本身不带领域列。 */
export interface AdmRealmOrgVo extends AuditFields {
  id: string;
  realmId: string;
  orgId: string;
}

/** 领域 ↔ 用户 绑定（adm_realm_user）。 */
export interface AdmRealmUserVo extends AuditFields {
  id: string;
  realmId: string;
  userId: string;
}

/** 组织 ↔ 用户 绑定（adm_org_user）：用户在某领域的某组织任职，不经人员档案。 */
export interface AdmOrgUserVo extends AuditFields {
  id: string;
  realmId: string;
  orgId: string;
  userId: string;
}

/**
 * 组织岗位任职：某人在某组织担任某岗位。
 *
 * OA 审批人（如部门主管）按这张表解析——`smw` 的 `org_leader` 取发起人所在组织
 * 及其上级组织里担任该岗位的人，所以「组织」与「人」必须绑在一起，不能靠角色
 * 范围推导。岗位取角色分组「岗位」（含子分组）下的启用角色。
 */
export interface AdmOrgUserRoleVo extends AuditFields {
  id: string;
  orgId: string;
  userId: string;
  roleId: string;
}

export interface AdmLoginLogVo extends AuditFields {
  id: string;
  userId?: string;
  loginMs: string;
  logoutMs?: string;
  /** 结束原因：logout/replaced/timeout/revoked/expired/migration */
  logoutReason?: string;
  loginIp: string;
  /** 设备标识（雪花 ID）；2026-12-11 之前的历史会话为空 */
  deviceId?: string;
  /** 客户端类型：web/ios/android/pc/other */
  clientType?: string;
}

export interface AdmLoginFailLogVo extends AuditFields {
  id: string;
  /** 已知用户；账号不存在或请求无法解析时为空。 */
  userId?: string;
  loginAccount: string;
  /** bad_credentials/locked/disabled/expired/ambiguous_account/invalid_request/invalid_json/internal_error/rejected */
  failReason: string;
  failDetail?: string;
  loginIp: string;
  loginMs: string;
}

/** 初始密码生成规则（`GET|PUT /adm/user/init-password-rule`）。 */
export interface AdmInitPasswordRuleVo {
  /** fixed / random / login_name / mobile_last / user_code / id_card_last / pinyin / template */
  mode: string;
  /** 固定口令明文；mode=fixed 时使用 */
  fixed: string;
  /** 随机口令长度，1~64 */
  length: string;
  /** digit / lower / upper / alpha / alnum / alnum_symbol */
  charset: string;
  /** 派生方式截取位数 / 追加的随机数字位数，0~32 */
  suffixLen: string;
  /** 自定义模板 */
  template: string;
}

/** 一次生成的初始口令；明文仅此一次返回。 */
export interface AdmInitPasswordVo {
  userId: string;
  password: string;
  mode: string;
}

/** 一条在线会话（`GET /adm/online-user/page`）。 */
export interface AdmOnlineUserVo {
  /** 会话 ID（= 登录日志 ID，令牌里的 jti） */
  id: string;
  userId?: string;
  userName?: string;
  nickName?: string;
  loginIp: string;
  /** web / ios / android / pc / other */
  clientType?: string;
  deviceId?: string;
  loginMs: string;
  /** 最后一次通过网关鉴权的请求时间 */
  lastActiveMs: string;
  /** 空闲到期时刻；到点后网关就不再认这条会话 */
  expireMs: string;
  /** 该会话的空闲时长 */
  idleMs: string;
  /** 该账号生效的同时在线会话上限（账号专属优先）；0 = 不限制 */
  maxOnlinePerUser: string;
  /** 该上限是否来自账号专属配置 */
  perUserLimitCustom: boolean;
}

export interface AdmOnlineClientCountVo {
  clientType?: string;
  count: string;
}

/** 在线汇总；`gatewayTracking = false` 表示网关没写在线集合，按登录日志兜底。 */
export interface AdmOnlineStatsVo {
  onlineTotal: string;
  onlineUsers: string;
  clientCounts: AdmOnlineClientCountVo[];
  /** 0 = 不限制 */
  maxOnlineTotal: string;
  /** 0 = 不限制 */
  maxOnlinePerUser: string;
  gatewayTracking: boolean;
}

export interface AdmOnlineUserPageVo {
  page: PageRx<AdmOnlineUserVo>;
  stats: AdmOnlineStatsVo;
}

/** 同时在线数上限；0 = 不限制 */
export interface AdmOnlineLimitVo {
  maxOnlineTotal: string;
  maxOnlinePerUser: string;
}

/** 某账号的同时在线数上限；`inherited = true` 表示用的是全局默认。 */
export interface AdmUserOnlineLimitVo {
  userId: string;
  maxOnlinePerUser: string;
  inherited: boolean;
}

/** 登录日志页专用最小目录；不含手机号、邮箱、证件号等账号资料。 */
export interface AdmLoginUserDirectory {
  users: Array<{ id: string; personId?: string; name: string; code?: string; nickName?: string; enabled: boolean }>;
  persons: Array<{ id: string; name: string }>;
  realms: Array<{ id: string; name: string }>;
  orgs: Array<{ id: string; name: string; treeCode: string }>;
  realmUsers: Array<{ realmId: string; userId: string }>;
  realmOrgs: Array<{ realmId: string; orgId: string }>;
  orgUsers: Array<{ realmId: string; orgId: string; userId: string }>;
}

export interface AdmOpLogVo extends AuditFields {
  id: string;
  userId: string;
  /** 操作类型码（adm_op_type.code），界面按字典显示中文名。 */
  opTypeCode: string;
  opTitle: string;
  opUrn: string;
  remark?: string;
  /** 所属登录会话（adm_login_log.id）；内网直连或历史记录为空 */
  loginLogId?: string;
}

export interface AdmLockLogVo extends AuditFields {
  id: string;
  /** 锁定 / 解锁流水可能由系统任务写入，用户为空时按空值展示。 */
  userId?: string;
  lockMs: string;
  lockReason: string;
  unlockMs?: string;
  unlockReason?: string;
}

/** 登录后落 localStorage 的会话；expireMs 是后端令牌到期时间。 */
export interface AuthSession {
  token: string;
  tokenType: string;
  expireMs: string;
  userId: string;
  name: string;
  nickName?: string;
  /** 账号头像相对路径 `/oss-rs-svr/oss/file/preview/{refid}.{ext}`；空表示没设 */
  accountAvatar?: string;
  loginPswdDefault: boolean;
  /** 当前账号是否已设置审核口令 */
  auditPswdSet: boolean;
  loginLogId: string;
}

/** `GET /adm/auth/me` 的响应体：当前用户 + 角色 + 权限 + 可见菜单。 */
export interface AdmMeVo {
  user: AdmUserVo;
  roles: AdmRoleVo[];
  perms: AdmPermVo[];
  menus: AdmMenuVo[];
  permUrns: string[];
  /** 角色可见范围（领域 / 组织 / 应用三条轴）；后端按此强制过滤 */
  scopes: AdmRoleScopeVo[];
  /** 当前生效的首页配置 */
  dashboard?: AdmDashboardVo;
}

/** 角色可见范围：领域 / 组织 / 应用三条轴各一张表，合并下发。 */
export interface AdmRoleScopeVo {
  id: string;
  roleId: string;
  roleName?: string;
  realmId?: string;
  orgId?: string;
  appId?: string;
  /** `realm` / `org` / `app` */
  scopeType: string;
}

/** 首页配置里的一条 widget 明细。 */
export interface AdmDashboardWidgetVo {
  id: string;
  dashboardId: string;
  widgetType: string;
  title: string;
  /** 逻辑服务键，如 `adm`；真实地址在服务端注册表 */
  service: string;
  /** 逻辑端点键，如 `stats.count` */
  endpoint: string;
  params?: Record<string, unknown>;
  permUrn?: string;
  scopeAware: boolean;
  sortOrder: number;
  enabled: boolean;
}

/** 一份角色级（或全局）首页配置。 */
export interface AdmDashboardVo {
  id: string;
  roleId?: string;
  roleName?: string;
  name: string;
  remark?: string;
  enabled: boolean;
  /** `role` / `global` / `preview` */
  source: string;
  widgets: AdmDashboardWidgetVo[];
  scopeAware: boolean;
}

/**
 * 各服务按同一契约返回的 widget 数据信封。
 *
 * 前端只渲染这个结构，不感知数据来自哪个服务；`status` 非 `ok` 时卡片
 * 显示「暂不可用」，不影响其它 widget，也不隐藏卡片。
 */
export interface AdmWidgetDataVo {
  widgetType: string;
  title: string;
  status: "ok" | "disabled" | "forbidden" | "error";
  data?: unknown;
  error?: string;
  generatedMs: string;
}

/**
 * 首页卡片的视图模型 = 配置里的展示信息 + 服务返回的信封。
 *
 * `loading` 是前端本地状态；卡片先占位再填充，避免布局跳动。
 */
export interface DashboardWidgetView {
  key: string;
  widgetType: string;
  title: string;
  scopeAware: boolean;
  sortOrder: number;
  status: "loading" | "ok" | "disabled" | "forbidden" | "error";
  data?: unknown;
  error?: string;
  generatedMs?: string;
}

export interface TrendPoint {
  date: string;
  count: number;
}

export interface TodoItem {
  code: string;
  label: string;
  count: number;
  path?: string;
  severity: string;
}

export interface RecentLogItem {
  id: string | number;
  userId?: string;
  userName?: string;
  timeMs: string | number;
  ip?: string;
  title?: string;
  urn?: string;
}

/** widget 类型目录（管理页下拉用）。 */
export interface AdmWidgetTypeVo extends AuditFields {
  id: string;
  code: string;
  name: string;
  defaultService: string;
  defaultEndpoint: string;
  description?: string;
  defaultParams?: Record<string, unknown>;
  defaultPermUrn?: string;
  defaultScopeAware: boolean;
  sortOrder: number;
  enabled: boolean;
}

/** widget 逻辑端点目录项；不含 URL / 凭据 / 健康状态。 */
export interface AdmWidgetEndpointVo {
  key: string;
  name: string;
  method: string;
  paramsHint?: string;
  enabled: boolean;
  note?: string;
}

/** 逻辑服务与其端点；地址由 gatex 按服务名解析。 */
export interface AdmWidgetServiceVo {
  code: string;
  name: string;
  enabled: boolean;
  note?: string;
  endpoints: AdmWidgetEndpointVo[];
}

/** 保存首页配置的请求体。 */
export interface AdmDashboardSaveInput {
  roleId?: string;
  name: string;
  remark?: string;
  enabled: boolean;
  widgets: Array<Omit<AdmDashboardWidgetVo, "id" | "dashboardId" | "sortOrder">>;
}

/**
 * 前端侧的鉴权视图，完全来自后端 `GET /adm/auth/me`。
 *
 * 后端已按 role-user / role-menu / role-perm 过滤：`menus` 只含当前用户
 * 可见的菜单，`permUrns` 只含已授权且启用的权限。
 */
export type Authz = Omit<SharedAuthz<AdmDashboardVo>, "roles" | "perms" | "menus" | "scopes"> & {
  roles: AdmRoleVo[];
  perms: AdmPermVo[];
  menus: AdmMenuVo[];
  scopes: AdmRoleScopeVo[];
};