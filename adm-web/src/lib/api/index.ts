import { API_BASE, request, toQueryString } from "@/lib/http";
import { authHeaders } from "@/lib/auth-core";
import type {
  AdmAppVo,
  AdmDashboardSaveInput,
  AdmDashboardVo,
  AdmDashboardWidgetVo,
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
  AdmOpTypeVo,
  AdmOrgTypeVo,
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
  PageQuery,
  PageRx,
  TreeDeletePreview,
} from "@/lib/types";

/** 业务接口要求 `Authorization: Bearer`；`X-User-Id` 由 http.ts 从会话里自动补，服务端中间件会覆盖成令牌里的用户。 */
type Payload = Record<string, unknown>;

export interface CrudApi<T> {
  prefix: string;
  page: (query?: PageQuery) => Promise<PageRx<T>>;
  /**
   * 检索分页：`{prefix}/search/page`，支持 Bean Searcher 字段运算符。
   * 用于带日期范围（`字段-op=bt`）等非等值条件的搜索行。
   */
  searchPage: (query?: PageQuery) => Promise<PageRx<T>>;
  /**
   * 检索列表（不分页）：`{prefix}/search/list`，与 search/page 同一套 Bean Searcher
   * 运算符，但一次返回全部命中行。树形列表用它整棵树取出，前端只做收起 / 展开。
   */
  searchList: (query?: PageQuery) => Promise<T[]>;
  list: (query?: PageQuery) => Promise<T[]>;
  get: (id: string) => Promise<T | undefined>;
  /** 新增成功时服务端在 extra 里回传新建实体，调用方可据此建关联（如组织→领域）。 */
  add: (body: Payload) => Promise<T | undefined>;
  modify: (body: Payload) => Promise<unknown>;
  save: (body: Payload) => Promise<unknown>;
  /** 与 `save` 只差一步：有 id 但记录不存在时按该 id 补建，而不是报错 */
  upsert: (body: Payload) => Promise<unknown>;
  remove: (id: string) => Promise<unknown>;
  /**
   * 树形删除预检：返回将级联删除的子孙数量、名单与引用阻塞原因。
   * 对应 `GET {prefix}/delete-preview/{id}`，仅树形实体提供。
   */
  deletePreview: (id: string) => Promise<TreeDeletePreview | undefined>;
  /**
   * 统一重排：提交同组完整 id 顺序，服务端整体重算为连续序号。
   * 对应 `POST {prefix}/reorder`，请求体为 `{ ids }`。
   */
  reorder: (ids: string[]) => Promise<unknown>;
}

/** 22 个宏生成接口里前端实际用到的 9 个（树形实体多一个删除预检）。 */
export function crudApi<T>(prefix: string): CrudApi<T> {
  return {
    prefix,
    page: async (query) => {
      const data = await request<PageRx<T>>(`${prefix}/page${toQueryString(query)}`);
      return data ?? { pageNum: "1", total: "0", list: [] };
    },
    searchPage: async (query) => {
      const data = await request<PageRx<T>>(`${prefix}/search/page${toQueryString(query)}`);
      return data ?? { pageNum: "1", total: "0", list: [] };
    },
    searchList: async (query) =>
      (await request<T[]>(`${prefix}/search/list${toQueryString(query)}`)) ?? [],
    list: async (query) => (await request<T[]>(`${prefix}/list${toQueryString(query)}`)) ?? [],
    get: (id) => request<T>(`${prefix}/${encodeURIComponent(id)}`),
    add: (body) => request<T>(`${prefix}`, { method: "POST", body }),
    modify: (body) => request(`${prefix}`, { method: "PUT", body }),
    save: (body) => request(`${prefix}/save`, { method: "POST", body }),
    upsert: (body) => request(`${prefix}/upsert`, { method: "POST", body }),
    remove: (id) => request(`${prefix}/${encodeURIComponent(id)}`, { method: "DELETE" }),
    deletePreview: (id) =>
      request<TreeDeletePreview>(`${prefix}/delete-preview/${encodeURIComponent(id)}`),
    reorder: (ids) => request(`${prefix}/reorder`, { method: "POST", body: { ids } }),
  };
}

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

export const opLogApi = crudApi<AdmOpLogVo>("/adm/op-log");

export const userApi = {
  ...crudApi<AdmUserVo>("/adm/user"),
  /** 把指定用户的登录口令重置为服务端配置的默认口令 */
  resetPassword: (id: string) =>
    request(`/adm/user/${encodeURIComponent(id)}/reset-password`, { method: "POST" }),
  /** 手工解锁账号，必须给出解锁原因（写入锁定流水） */
  unlock: (id: string, unlockReason: string) =>
    request(`/adm/user/${encodeURIComponent(id)}/unlock`, {
      method: "POST",
      body: { unlockReason },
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
