import { API_BASE, request, toQueryString } from "@/lib/http";
import { crudApi, type CrudApi } from "@/lib/crud-api";
import { authHeaders } from "@/lib/auth-core";
import { sharedCredentialWritePath } from "@/lib/appAccessWriteContract";
import type {
  AdmAppVo,
  AdmAppAuthStatusVo,
  AdmAppAuthConfigInput,
  AdmSharedCredentialInput,
  AdmDashboardSaveInput,
  AdmDashboardVo,
  AdmDashboardWidgetVo,
  AdmInitPasswordRuleVo,
  AdmInitPasswordVo,
  AdmLoginFailLogVo,
  AdmLoginLogVo,
  AdmLoginUserDirectory,
  AdmLoginVo,
  AdmOpLogVo,
  AdmLogoutVo,
  AdmMeVo,
  AdmMenuRefImportVo,
  AdmMenuRefResyncVo,
  AdmMenuVo,
  AdmOnlineLimitVo,
  AdmOnlineUserPageVo,
  AdmUserOnlineLimitVo,
  PageQuery,
  AdmOpTypeVo,
  AdmOrgTypeVo,
  AdmOrgUserRoleVo,
  AdmOrgUserVo,
  AdmOrgVo,
  AdmPermGroupVo,
  AdmPermVo,
  AdmPersonCodeTypeVo,
  AdmPersonTagTypeVo,
  AdmPersonTypeVo,
  AdmPersonVo,
  AdmRealmOrgVo,
  AdmRealmUserVo,
  AdmRealmVo,
  AdmRoleGroupVo,
  AdmRoleAppScopeVo,
  AdmRoleMenuVo,
  AdmRolePermVo,
  AdmRoleUserVo,
  AdmRoleVo,
  AdmUserVo,
  AdmVerifyAuditPasswordVo,
  AdmWidgetServiceVo,
  AdmWidgetTypeVo,
} from "@/lib/types";

/** 业务接口要求 `Authorization: Bearer`；`X-User-Id` 由 http.ts 从会话里自动补，服务端中间件会覆盖成令牌里的用户。 */
type Payload = Record<string, unknown>;

export { crudApi };
export type { CrudApi };

/**
 * 上传头像到 oss-rs-svr，返回可直接存进 `account_avatar` 的相对路径。
 *
 * 为什么不是扔给 adm-svr 转存：文件本来就该落在对象存储里，让 adm-svr 收一遍再转发
 * 等于把 100MB 的文件体塞进业务服务。这里前端直连 oss-rs-svr 的上传接口
 * `POST /oss/file/upload/{bucket}`，桶名用 `img`（图片桶），返回的 `previewUrl`
 * 形如 `/oss/file/preview/{refid}.png`，补上服务名前缀就是网关可路由的地址。
 *
 * 生产同源：`/oss-rs-svr` 由网关按服务名剥前缀后转给 oss-rs-svr（要登录态）。
 * 开发：vite 已配 `/oss-rs-svr` 代理，落到本机 oss-rs-svr。
 */
export async function uploadAvatar(file: File): Promise<string> {
  const ext = /\.([A-Za-z0-9]+)$/.exec(file.name)?.[1]?.toLowerCase() ?? "";
  const form = new FormData();
  // 展示名先给，文件 part 必须最后：oss-rs-svr 逐个读 part，遇到文件才开始落盘。
  form.append("fileName", ext ? `avatar-${Date.now()}.${ext}` : `avatar-${Date.now()}`);
  form.append("file", file);

  const headers = new Headers();
  for (const [name, value] of Object.entries(authHeaders())) headers.set(name, value);

  const response = await fetch(`${API_BASE}/oss-rs-svr/oss/file/upload/img`, {
    method: "POST",
    credentials: "include",
    headers,
    body: form,
  });
  const text = await response.text();
  let payload: { result?: number; msg?: string; extra?: { previewUrl?: string } } | undefined;
  try {
    payload = text ? JSON.parse(text) : undefined;
  } catch {
    payload = undefined;
  }
  if (!response.ok || !payload || payload.result !== 1) {
    throw new Error(payload?.msg || `头像上传失败（HTTP ${response.status}）`);
  }
  const preview = payload.extra?.previewUrl;
  if (!preview) throw new Error("头像已上传，但对象存储没有返回预览地址");
  return `/oss-rs-svr${preview}`;
}

export const loginLogApi = {
  ...crudApi<AdmLoginLogVo>("/adm/login-log"),
  userDirectory: () => request<AdmLoginUserDirectory>("/adm/login-log/user-directory"),
};

export const loginFailLogApi = {
  ...crudApi<AdmLoginFailLogVo>("/adm/login-fail-log"),
};

/**
 * 在线用户：列表与汇总一次返回，强制下线与上限设置是独立写接口。
 *
 * 不套 `crudApi`：在线会话不是一张可增删改的表，分页参数与响应结构都不一样。
 */
export const onlineUserApi = {
  /** 在线会话分页 + 汇总；`page`/`size` 走查询串，其它筛选同名字段 */
  page: (query?: PageQuery) =>
    request<AdmOnlineUserPageVo>(`/adm/online-user/page${toQueryString(query)}`),
  /** 读取同时在线数上限 */
  limit: () => request<AdmOnlineLimitVo>("/adm/online-user/limit"),
  /** 修改上限；`0` 表示不限制。后端 DTO 是 u64，必须传数字而不是字符串 */
  saveLimit: (body: { maxOnlineTotal: number; maxOnlinePerUser: number }) =>
    request<AdmOnlineLimitVo>("/adm/online-user/limit", { method: "PUT", body }),
  /** 读取某账号的专属上限（没有配置时 inherited=true，值为全局默认） */
  userLimit: (userId: string) =>
    request<AdmUserOnlineLimitVo>(
      `/adm/online-user/user/${encodeURIComponent(userId)}/limit`,
    ),
  /** 设置/删除某账号的专属上限；传 null 删除配置、回到全局默认 */
  saveUserLimit: (userId: string, maxOnlinePerUser: number | null) =>
    request<AdmUserOnlineLimitVo>(
      `/adm/online-user/user/${encodeURIComponent(userId)}/limit`,
      { method: "PUT", body: { maxOnlinePerUser } },
    ),
  /** 强制单条会话下线；`false` 表示会话已结束 */
  kick: (id: string) =>
    request<boolean>(`/adm/online-user/${encodeURIComponent(id)}`, { method: "DELETE" }),
  /** 强制某账号全部下线，返回本次结束的会话条数（U64 走 JSON 字符串） */
  kickUser: (userId: string) =>
    request<string>(`/adm/online-user/user/${encodeURIComponent(userId)}`, {
      method: "DELETE",
    }),
};

export const opLogApi = crudApi<AdmOpLogVo>("/adm/op-log");

export const userApi = {
  ...crudApi<AdmUserVo>("/adm/user"),
  /** 读取初始密码生成规则 */
  initPasswordRule: () => request<AdmInitPasswordRuleVo>("/adm/user/init-password-rule"),
  /** 保存规则；fixed 固定口令也在其中，能读选项的管理员可见明文 */
  saveInitPasswordRule: (rule: {
    mode: string;
    fixed: string;
    length: number;
    charset: string;
    suffixLen: number;
    template: string;
  }) =>
    request<AdmInitPasswordRuleVo>("/adm/user/init-password-rule", {
      method: "PUT",
      body: rule,
    }),
  /** 新建账号留空口令后补生成；明文仅此一次返回 */
  generateInitPassword: (id: string) =>
    request<AdmInitPasswordVo>(`/adm/user/${encodeURIComponent(id)}/init-password`, {
      method: "POST",
    }),
  /** 按当前初始密码生成规则重置登录口令；明文仅此一次返回 */
  resetPassword: (id: string) =>
    request<AdmInitPasswordVo>(`/adm/user/${encodeURIComponent(id)}/reset-password`, {
      method: "POST",
    }),
  /** 批量启用/停用账号；最多 500 个，禁止停用当前登录账号 */
  batchEnabled: (ids: string[], enabled: boolean) =>
    request<{ updated?: string | number }>("/adm/user/batch-enabled", {
      method: "POST",
      body: { ids, enabled },
    }),
  /** 手工解锁账号，必须给出解锁原因（写入锁定流水） */
  unlock: (id: string, unlockReason: string) =>
    request(`/adm/user/${encodeURIComponent(id)}/unlock`, {
      method: "POST",
      body: { unlockReason },
    }),
  /** 保存账号专属会话有效期；传 null 清空对应覆盖、回到全局默认 */
  saveSessionTtl: (
    id: string,
    sessionTtlMs: number | null,
    sessionIdleMs: number | null,
  ) =>
    request(`/adm/user/${encodeURIComponent(id)}/session-ttl`, {
      method: "PUT",
      body: { sessionTtlMs, sessionIdleMs },
    }),
};
export const roleApi = crudApi<AdmRoleVo>("/adm/role");
export const roleGroupApi = crudApi<AdmRoleGroupVo>("/adm/role-group");
export const menuApi = crudApi<AdmMenuVo>("/adm/menu");
/**
 * 聚合应用的引用菜单：装配 / 纠偏。
 *
 * 两个接口都不收 `path / component / linkType / icon / keepAlive`——快照由服务端按来源
 * 菜单写入，让调用方传等于把「快照与来源一致」这件事交给客户端保证。
 */
export const menuRefApi = {
  /** 批量装配：把来源应用的若干子树摘进聚合应用（`srcTreeCodes` 为空表示整棵源树） */
  import: (body: Payload) =>
    request<AdmMenuRefImportVo>("/adm/menu/ref/import", { method: "POST", body }),
  /** 按行重刷快照：`{ id }`；来源已不可用时该行会被停用而不是删除 */
  resync: (body: Payload) =>
    request<AdmMenuRefResyncVo>("/adm/menu/ref/resync", { method: "POST", body }),
};

export const permApi = crudApi<AdmPermVo>("/adm/perm");
export const permGroupApi = crudApi<AdmPermGroupVo>("/adm/perm-group");
export const realmApi = crudApi<AdmRealmVo>("/adm/realm");
export const appApi = crudApi<AdmAppVo>("/adm/app");

/** 应用访问认证策略与共享凭证；独立于通用应用 CRUD，避免秘密字段进入列表/编辑回显。 */
export const appAccessApi = {
  status: (appId: string) =>
    request<AdmAppAuthStatusVo>(`/adm/app/${encodeURIComponent(appId)}/access`),
  saveConfig: (appId: string, body: AdmAppAuthConfigInput) =>
    request<void>(`/adm/app/${encodeURIComponent(appId)}/access/config`, {
      method: "PUT",
      body,
    }),
  saveShared: (appId: string, body: AdmSharedCredentialInput) =>
    request<void>(sharedCredentialWritePath(appId), {
      method: "PUT",
      body,
    }),
};
export const orgApi = crudApi<AdmOrgVo>("/adm/org");
export const orgTypeApi = crudApi<AdmOrgTypeVo>("/adm/org-type");
export const personApi = crudApi<AdmPersonVo>("/adm/person");
export const personCodeTypeApi = crudApi<AdmPersonCodeTypeVo>("/adm/person-code-type");
export const personTypeApi = crudApi<AdmPersonTypeVo>("/adm/person-type");
export const personTagTypeApi = crudApi<AdmPersonTagTypeVo>("/adm/person-tag-type");
export const opTypeApi = crudApi<AdmOpTypeVo>("/adm/op-type");
export const roleUserApi = crudApi<AdmRoleUserVo>("/adm/role-user");
export const roleAppScopeApi = crudApi<AdmRoleAppScopeVo>("/adm/role-app-scope");
export const roleMenuApi = crudApi<AdmRoleMenuVo>("/adm/role-menu");
export const rolePermApi = crudApi<AdmRolePermVo>("/adm/role-perm");
export const realmOrgApi = crudApi<AdmRealmOrgVo>("/adm/realm-org");
export const realmUserApi = crudApi<AdmRealmUserVo>("/adm/realm-user");
export const orgUserApi = crudApi<AdmOrgUserVo>("/adm/org-user");
export const orgUserRoleApi = crudApi<AdmOrgUserRoleVo>("/adm/org-user-role");

export interface LoginInput {
  account: string;
  /** 已做过一次 SM3 的 64 位小写十六进制 */
  loginPswd: string;
}

export async function login(input: LoginInput): Promise<AdmLoginVo> {
  const data = await request<AdmLoginVo>("/adm/auth/login", {
    method: "POST",
    body: input,
    userHeader: false,
  });
  if (!data) throw new Error("登录没有成功，请重试");
  return data;
}

export async function logout(): Promise<AdmLogoutVo | undefined> {
  return request<AdmLogoutVo>("/adm/auth/logout", { method: "POST", userHeader: false });
}

export interface ChangePasswordInput {
  /** 旧口令的一次摘要，64 位小写十六进制 */
  oldPswd: string;
  /** 新口令的一次摘要，64 位小写十六进制 */
  newPswd: string;
}

export const authApi = {
  /** 当前用户资料 + 角色 + 权限 + 可见菜单（真实 RBAC 聚合） */
  me: () => request<AdmMeVo>("/adm/auth/me"),
  /** 个人中心改密：不复用 PUT /adm/user */
  changePassword: (body: ChangePasswordInput) =>
    request("/adm/auth/change-password", { method: "POST", body }),
  /**
   * 高危操作前校验当前用户的审核口令。
   * 入参是明文口令的一次 SM3 摘要（64 位十六进制），失败按 `code` 区分原因。
   * 审核口令为空时由服务端回退校验登录口令，这里只传一个字段、不做任何分支。
   */
  verifyAuditPassword: (auditPswd: string) =>
    request<AdmVerifyAuditPasswordVo>("/adm/auth/verify-audit-password", {
      method: "POST",
      body: { auditPswd },
    }),
};

/**
 * 首页配置与 adm 域 widget 数据。
 *
 * adm-svr 只返回自己的配置与逻辑端点目录；跨服务数据由前端经 gatex
 * 并行直连各服务（见 `lib/widget-fetch.ts`）。配置里绝不出现 URL。
 */
export const dashboardApi = {
  /** 当前用户按角色优先级生效的首页配置 */
  effective: () => request<AdmDashboardVo | null>("/adm/dashboard/effective"),
  listConfigs: async () =>
    (await request<AdmDashboardVo[]>("/adm/dashboard/config/list")) ?? [],
  getConfig: (roleId?: string) =>
    request<AdmDashboardVo | null>(`/adm/dashboard/config${toQueryString({ roleId })}`),
  saveConfig: (body: AdmDashboardSaveInput) =>
    request<AdmDashboardVo>("/adm/dashboard/config", { method: "PUT", body }),
  deleteConfig: (roleId: string) =>
    request<boolean>(`/adm/dashboard/config${toQueryString({ roleId })}`, { method: "DELETE" }),
  widgetTypes: async () =>
    (await request<AdmWidgetTypeVo[]>("/adm/dashboard/widget-type")) ?? [],
  /** 逻辑 service/endpoint 目录；仅用于下拉与前端寻址，不含真实地址 */
  endpoints: async () =>
    (await request<AdmWidgetServiceVo[]>("/adm/dashboard/endpoints")) ?? [],
};

/** 供管理页在本地编辑时复用的控件类型。 */
export type DashboardWidgetDraft = AdmDashboardWidgetVo;
