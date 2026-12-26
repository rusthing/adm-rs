import { useCallback, useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import type { CrudColumn } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import { Activity, AlertTriangle, Ban, CheckCircle2, History, KeyRound, Lock } from "lucide-react";
import { subtreeIds } from "@/components/crud/scope";
import { ManagedPicker } from "@/components/picker/ManagedPicker";
import { EmptyState, ErrorBlock, PageHeader } from "@/components/ui/primitives";
import { TabBar } from "@/components/ui/tabs";
import { useAuth } from "@/auth/AuthContext";
import { activeRecords } from "@/lib/active";
import { loginLogApi, opLogApi } from "@/lib/api";
import { useOpTypeOptions } from "@/lib/queries";
import type {
  AdmLoginFailLogVo,
  AdmLoginLogVo,
  AdmLoginUserDirectory,
  AdmOpLogVo,
  PageQuery,
} from "@/lib/types";
import { cn, formatMs, shortId } from "@/lib/utils";
import { SpecTable } from "@/components/SpecTable";
import { SplitPane } from "@/components/ui/split-pane";

/** 进行中会话的联动窗口随当前时间向前扩展；已结束会话固定到登出时间。 */
function sessionEndMs(row: AdmLoginLogVo): number {
  return row.logoutMs ? Number(row.logoutMs) : Date.now();
}

function duration(row: AdmLoginLogVo): string {
  if (!row.logoutMs) return "未结束";
  const start = Number(row.loginMs);
  const end = Number(row.logoutMs);
  if (!Number.isFinite(start) || !Number.isFinite(end) || end <= 0) return "--";
  const seconds = Math.max(0, Math.round((end - start) / 1000));
  if (seconds < 60) return `${seconds} 秒`;
  const minutes = Math.floor(seconds / 60);
  return `${minutes} 分 ${seconds % 60} 秒`;
}

const LOGOUT_REASON_LABELS: Record<string, string> = {
  logout: "主动登出",
  replaced: "重复登录顶号",
  timeout: "空闲超时",
  revoked: "强制下线",
  expired: "令牌过期",
  migration: "历史归并",
};

const CLIENT_TYPE_LABELS: Record<string, string> = {
  web: "浏览器",
  ios: "iOS",
  android: "Android",
  pc: "桌面端",
  other: "其它",
};

function clientTypeLabel(row: AdmLoginLogVo): string {
  if (row.clientType) return CLIENT_TYPE_LABELS[row.clientType] ?? row.clientType;
  // 2026-12-11 之前没有这一列，历史行按浏览器看
  return row.deviceId ? "未知端" : "浏览器";
}

function logoutReason(row: AdmLoginLogVo): string {
  if (!row.logoutMs) return "未结束";
  if (!row.logoutReason) return "--";
  return LOGOUT_REASON_LABELS[row.logoutReason] ?? row.logoutReason;
}

type DirectoryUser = AdmLoginUserDirectory["users"][number];

/** 左侧账号与人员信息：只展示目录接口提供的最小字段。 */
function UserPersonDetail({
  row,
  directory,
}: {
  row: AdmLoginLogVo | null;
  directory?: AdmLoginUserDirectory;
}) {
  const user = directory?.users.find((item) => item.id === row?.userId);
  const person = directory?.persons.find((item) => item.id === user?.personId);
  const realms = (directory?.realmUsers ?? [])
    .filter((binding) => binding.userId === row?.userId)
    .map((binding) => directory?.realms.find((realm) => realm.id === binding.realmId)?.name)
    .filter(Boolean);
  const orgNames = (directory?.orgUsers ?? [])
    .filter((binding) => binding.userId === row?.userId)
    .map((binding) => directory?.orgs.find((org) => org.id === binding.orgId)?.name)
    .filter(Boolean);

  return (
    <section className="flex min-h-0 flex-1 flex-col rounded-[14px] border border-line bg-surface shadow-panel">
      <header className="shrink-0 border-b border-line px-4 py-2.5">
        <h2 className="text-[13px] font-semibold text-ink">用户及人员信息</h2>
      </header>
      {!row ? (
        <div className="flex flex-1 items-center justify-center px-4 py-6 text-center text-[12.5px] text-muted">
          在上方选择一条登录记录后显示。
        </div>
      ) : (
        <div className="min-h-0 flex-1 space-y-3 overflow-auto px-4 py-3 text-[12.5px]">
          <DetailRow label="登录账号" value={user?.name ?? (row.userId ? `#${shortId(row.userId)}` : "未知账号")} />
          <DetailRow label="用户编码" value={user?.code || "--"} mono />
          <DetailRow label="昵称" value={user?.nickName || "--"} />
          <DetailRow label="用户 ID" value={row.userId ?? "--"} mono />
          <DetailRow
            label="关联人员"
            value={person ? person.name : user ? "纯账号 / 未关联人员" : "--"}
          />
          <DetailRow label="所属领域" value={[...new Set(realms)].join("、") || "--"} />
          <DetailRow label="所属组织" value={[...new Set(orgNames)].join("、") || "--"} />
          <div className="my-2 border-t border-line/80" />
          <DetailRow label="登录 IP" value={row.loginIp} mono />
          <DetailRow label="客户端" value={clientTypeLabel(row)} />
          <DetailRow label="设备标识" value={row.deviceId ?? "--"} mono />
          <DetailRow label="登录时间" value={formatMs(row.loginMs)} />
          <DetailRow label="结束时间" value={row.logoutMs ? formatMs(row.logoutMs) : "--"} />
          <DetailRow label="会话时长" value={duration(row)} />
          <DetailRow label="结束原因" value={logoutReason(row)} />
          <DetailRow label="日志编号" value={row.id} mono />
        </div>
      )}
    </section>
  );
}

function DetailRow({ label, value, mono = false }: { label: string; value: string; mono?: boolean }) {
  return (
    <div className="grid grid-cols-[76px_minmax(0,1fr)] items-start gap-2">
      <span className="text-muted">{label}</span>
      <span className={cn("min-w-0 break-all text-ink-soft", mono && "font-mono text-[11px]")}>{value}</span>
    </div>
  );
}

const OP_PAGE_SIZE = 5;

/** 右侧操作审计：沿用操作日志权限，不通过登录日志接口间接扩权。 */
function SessionOps({ row, canRead }: { row: AdmLoginLogVo | null; canRead: boolean }) {
  const opTypesQuery = useOpTypeOptions(canRead && Boolean(row?.userId));
  const [page, setPage] = useState(1);

  useEffect(() => setPage(1), [row?.id]);

  // 2026-12-11 起的会话都带设备标识，操作审计也写了会话号，可以精确关联；
  // 更早的历史会话没有会话号，只能退回「同用户 + 登录时段」的近似口径。
  const exact = Boolean(row?.deviceId);

  const queryParams = useMemo<PageQuery>(() => {
    if (!row?.userId) return {};
    if (exact) {
      return {
        login_log_id: row.id,
        _page: page,
        _size: OP_PAGE_SIZE,
        _orderBy: "create_ms:desc",
      };
    }
    const begin = Number(row.loginMs);
    const end = sessionEndMs(row);
    return {
      user_id: row.userId,
      "create_ms-op": "bt",
      "create_ms-0": begin,
      "create_ms-1": end,
      _page: page,
      _size: OP_PAGE_SIZE,
      _orderBy: "create_ms:desc",
    };
  }, [row, page, exact]);

  const query = useQuery({
    queryKey: ["login-log", "linked-ops", row?.id, page, exact, row?.logoutMs, row?.logoutReason],
    queryFn: () => opLogApi.searchPage(queryParams),
    enabled: Boolean(canRead && row?.userId && Number.isFinite(Number(row.loginMs))),
    staleTime: 5_000,
    refetchInterval: row && !row.logoutMs ? 10_000 : false,
  });

  const typeNames = useMemo(() => {
    const map = new Map<string, string>();
    for (const item of opTypesQuery.data ?? []) map.set(item.code, item.name);
    return map;
  }, [opTypesQuery.data]);

  const total = Number(query.data?.total ?? 0);
  const logs = query.data?.list ?? [];

  return (
    <section className="flex min-h-0 flex-1 flex-col rounded-[14px] border border-line bg-surface shadow-panel">
      <header className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-line px-4 py-2.5">
        <div>
          <h2 className="text-[13px] font-semibold text-ink">该登录会话的操作</h2>
          <p className="mt-0.5 text-[11px] text-muted">
            {exact
              ? "按会话号精确关联，只含这次登录期间产生的写操作。"
              : "历史会话没有会话号，按同一用户与登录/结束时间关联；重叠会话可能出现相同记录。"}
          </p>
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-auto">
        {!row ? (
          <div className="flex h-full min-h-[110px] items-center justify-center px-4 text-[12.5px] text-muted">
            选择登录记录后联动显示操作审计。
          </div>
        ) : !row.userId ? (
          <div className="py-7"><EmptyState title="未知账号" description="这条登录记录没有关联用户，无法按用户查询操作。" /></div>
        ) : !canRead ? (
          <div className="py-7"><EmptyState title="无操作日志查看权限" description="如需查看联动操作，请授予操作日志只读权限。" /></div>
        ) : (
          <>
            {/* 规范 §4.4：加载中 / 空 / 失败都不许把整张表换掉，表头与工具条要一直在。 */}
            {query.isError && (
              <div className="px-3 pt-3">
                <ErrorBlock title="操作记录加载失败" error={query.error instanceof Error ? query.error : new Error("查询失败")} onRetry={() => void query.refetch()} />
              </div>
            )}
          <SpecTable<AdmOpLogVo>
            pageKey="adm-login-session-ops"
            minWidth={620}
            sortable={false}
            seq={false}
            tools={["refresh"]}
            columns={[
              { title: "操作时间", dataIndex: "createMs", render: (_value, log) => <span className="text-ink-soft">{formatMs(log.createMs)}</span> },
              { title: "类型", dataIndex: "opTypeCode", render: (_value, log) => <span className="text-ink-soft">{typeNames.get(log.opTypeCode) ?? log.opTypeCode}</span> },
              { title: "操作", dataIndex: "opTitle", ellipsis: true, render: (_value, log) => <span className="text-ink">{log.opTitle}</span> },
              { title: "访问路径", dataIndex: "opUrn", ellipsis: true, render: (_value, log) => <span className="font-mono text-[11px] text-muted">{log.opUrn}</span> },
              { title: "备注", dataIndex: "remark", ellipsis: true, render: (_value, log) => <span className="text-muted">{log.remark || "--"}</span> },
            ]}
            dataSource={logs}
            rowKey="id"
            loading={query.isLoading}
            onReload={() => void query.refetch()}
            pagination={{ current: page, pageSize: OP_PAGE_SIZE, total, onChange: setPage }}
            locale={{
              emptyText: query.isError ? (
                "请求失败，表头与工具条保留，可直接刷新重试"
              ) : (
                <EmptyState title="该时段暂无操作审计" description="当前只记录口令校验等少量审计，普通增删改尚未全部写入操作日志。" />
              ),
            }}
          />
          </>
        )}
      </div>
    </section>
  );
}

const FAIL_REASON_LABELS: Record<string, string> = {
  bad_credentials: "账号或口令错误",
  locked: "账号锁定",
  disabled: "账号停用",
  expired: "账号过期",
  ambiguous_account: "账号标识不唯一",
  invalid_request: "参数校验失败",
  invalid_json: "请求内容无法解析",
  internal_error: "系统异常",
  rejected: "其他业务拒绝",
};

const FAIL_REASON_OPTIONS = Object.entries(FAIL_REASON_LABELS).map(([value, label]) => ({
  value,
  label,
}));

type LoginLogTab = "success" | "failure";

const LOGIN_LOG_TABS: { value: LoginLogTab; label: string }[] = [
  { value: "success", label: "成功会话" },
  { value: "failure", label: "失败尝试" },
];

function LoginFailLogsTable({
  userById,
  personById,
  stats,
}: {
  userById: Map<string, AdmLoginUserDirectory["users"][number]>;
  personById: Map<string, AdmLoginUserDirectory["persons"][number]>;
  stats: ReturnType<typeof useCrudStatCards>;
}) {
  const columns: CrudColumn<AdmLoginFailLogVo>[] = [
    { key: "loginMs", label: "尝试时间", type: "datetime", filter: true, className: "whitespace-nowrap" },
    {
      key: "loginAccount",
      label: "登录账号",
      filter: true,
      className: "whitespace-nowrap",
      render: (row) => (
        <span className="inline-flex flex-col leading-tight">
          <span className="text-ink-soft">{row.loginAccount || "--"}</span>
          {row.userId && (
            <code className="font-mono text-[11px] text-muted">{shortId(row.userId)}</code>
          )}
        </span>
      ),
    },
    {
      key: "userId",
      label: "关联用户 / 人员",
      filter: {
        options: activeRecords([...userById.values()]).map((user) => ({ value: user.id, label: user.name })),
      },
      sortable: false,
      render: (row) => {
        const user = userById.get(row.userId ?? "");
        const person = personById.get(user?.personId ?? "");
        if (!user) return <span className="text-muted">账号不存在或无法关联</span>;
        return (
          <span className="inline-flex flex-col leading-tight">
            <span className="text-ink-soft">{user.name}</span>
            <span className="text-[11px] text-muted">
              {person ? person.name : "未关联人员"}
            </span>
          </span>
        );
      },
    },
    {
      key: "failReason",
      label: "失败原因",
      filter: { options: FAIL_REASON_OPTIONS },
      className: "whitespace-nowrap",
      render: (row) => (
        <span className="inline-flex rounded-full bg-danger/10 px-2 py-0.5 text-[11px] text-danger">
          {FAIL_REASON_LABELS[row.failReason] ?? row.failReason}
        </span>
      ),
    },
    {
      key: "failDetail",
      label: "详情",
      filter: true,
      sortable: false,
      truncate: true,
      render: (row) => row.failDetail || "--",
    },
    { key: "loginIp", label: "登录 IP", type: "code", filter: true },
    { key: "id", label: "日志编号", type: "id", filter: true },
  ];

  return (
    <CrudPage<AdmLoginFailLogVo>
      title="登录失败日志"
      showHeader={false}
      prefix="/adm/login-fail-log"
      exportEndpoint="/adm/login-fail-log/export"
      tableId="login-fail-log"
      columns={columns}
      extraQuery={stats.extraQuery}
      onStatFiltersChange={stats.onStatFiltersChange}
      onResetFilters={stats.onResetFilters}
      extraFilterActive={stats.extraFilterActive}
      fields={[]}
      itemLabel={(row) => row.id}
      defaultOrderBy="login_ms:desc"
      canCreate={false}
      canEdit={false}
      canDelete={false}
      filters={[{ type: "keyword", placeholder: "搜索账号 / IP / 详情" }]}
      emptyDescription="还没有失败登录记录。"
      toForm={() => ({})}
      toPayload={() => ({})}
    />
  );
}

export function LoginLogsPage() {
  const { hasPerm } = useAuth();
  const [activeTab, setActiveTab] = useState<LoginLogTab>("success");
  const [selected, setSelected] = useState<AdmLoginLogVo | null>(null);
  const [userId, setUserId] = useState("");
  useEffect(() => setSelected(null), [userId]);
  const directoryQuery = useQuery({
    queryKey: ["/adm/login-log", "user-directory"],
    queryFn: loginLogApi.userDirectory,
    staleTime: 60_000,
    retry: 0,
  });
  const directory = directoryQuery.data;
  const canReadOps = hasPerm("GET:/adm/op-log/search/page");

  const userById = useMemo(
    () => new Map((directory?.users ?? []).map((user) => [user.id, user])),
    [directory?.users],
  );
  const personById = useMemo(
    () => new Map((directory?.persons ?? []).map((person) => [person.id, person])),
    [directory?.persons],
  );

  /** 用户 → 组织：供选择器选中组织（含子树）时收窄。 */
  const userOrgIds = useMemo(() => {
    const map = new Map<string, string[]>();
    for (const binding of directory?.orgUsers ?? []) {
      const list = map.get(binding.userId) ?? [];
      list.push(binding.orgId);
      map.set(binding.userId, list);
    }
    return map;
  }, [directory?.orgUsers]);

  /** 组织 → 领域：领域绑定的是子树根，展开整棵子树供选择器页签收窄。 */
  const orgRealmIds = useMemo(() => {
    const map = new Map<string, Set<string>>();
    const orgs = directory?.orgs ?? [];
    for (const binding of directory?.realmOrgs ?? []) {
      for (const orgId of subtreeIds(orgs, binding.orgId)) {
        const realms = map.get(orgId) ?? new Set<string>();
        realms.add(binding.realmId);
        map.set(orgId, realms);
      }
    }
    return map;
  }, [directory?.orgs, directory?.realmOrgs]);

  const rowRealms = useCallback(
    (user: DirectoryUser) => {
      const ids = new Set(
        (directory?.realmUsers ?? []).filter((binding) => binding.userId === user.id).map((binding) => binding.realmId),
      );
      for (const orgId of userOrgIds.get(user.id) ?? []) {
        for (const realmId of orgRealmIds.get(orgId) ?? []) ids.add(realmId);
      }
      return [...ids];
    },
    [directory?.realmUsers, userOrgIds, orgRealmIds],
  );

  const columns: CrudColumn<AdmLoginLogVo>[] = [
    { key: "loginMs", label: "登录时间", type: "datetime", filter: true },
    {
      key: "userId",
      label: "用户",
      filter: { options: activeRecords(directory?.users).map((user) => ({ value: user.id, label: user.name })) },
      className: "whitespace-nowrap",
      render: (row) => {
        const user = userById.get(row.userId ?? "");
        return (
          <span className="inline-flex flex-col leading-tight">
            <span className="text-ink-soft">{user?.name ?? "--"}</span>
            <code className="font-mono text-[11px] text-muted">{shortId(row.userId)}</code>
          </span>
        );
      },
    },
    {
      key: "personId",
      label: "人员",
      sortable: false,
      className: "whitespace-nowrap",
      render: (row) => {
        const user = userById.get(row.userId ?? "");
        if (!user?.personId) return <span className="text-muted">--</span>;
        const person = personById.get(user.personId);
        return person ? (
          <span className="inline-flex flex-col leading-tight">
            <span className="text-ink-soft">{person.name}</span>
            {user.code && <code className="font-mono text-[11px] text-muted">{user.code}</code>}
          </span>
        ) : <span className="text-muted">{shortId(user.personId)}</span>;
      },
    },
    { key: "loginIp", label: "登录 IP", type: "code", filter: true },
    {
      key: "deviceId",
      label: "客户端 / 设备",
      filter: {
        fields: [
          {
            label: "客户端",
            field: "client_type",
            type: "text",
            options: Object.entries(CLIENT_TYPE_LABELS).map(([value, label]) => ({ value, label })),
          },
          { label: "设备", field: "device_id", type: "text", exact: true, required: false, placeholder: "设备标识" },
        ],
      },
      className: "whitespace-nowrap",
      render: (row) => (
        <span className="inline-flex flex-col leading-tight">
          <span className="text-ink-soft">{clientTypeLabel(row)}</span>
          {row.deviceId && (
            <code className="font-mono text-[11px] text-muted">{shortId(row.deviceId)}</code>
          )}
        </span>
      ),
    },
    { key: "duration", label: "会话时长", sortable: false, className: "whitespace-nowrap", render: duration },
    { key: "logoutMs", label: "登出时间", type: "datetime", filter: true },
    {
      key: "logoutReason",
      label: "结束原因",
      filter: {
        options: Object.entries(LOGOUT_REASON_LABELS).map(([value, label]) => ({ value, label })),
      },
      sortable: false,
      render: logoutReason,
    },
    { key: "id", label: "日志编号", type: "id", filter: true },
  ];

  const selectedUserId = userId;
  const extraQuery = useMemo<PageQuery>(() => ({ user_id: selectedUserId || undefined }), [selectedUserId]);
  const stats = useCrudStatCards({
    prefix: "/adm/login-log",
    storageKey: "adm-login-logs-stats",
    title: "登录会话概览",
    unit: "条",
    cols: "sm:grid-cols-3",
    scopeQuery: extraQuery,
    buckets: [
      {
        key: "all",
        label: "全部会话",
        query: {},
        icon: <History size={20} />,
        clickable: false,
        footer: "当前用户可见范围",
      },
      {
        key: "active",
        label: "未结束",
        query: { "logout_ms-op": "nl" },
        icon: <Activity size={20} />,
        accent: "warn",
        footer: "点击只看未结束会话",
      },
      {
        key: "ended",
        label: "已结束",
        query: { "logout_ms-op": "nn" },
        icon: <CheckCircle2 size={20} />,
        accent: "success",
        footer: "点击只看已结束会话",
      },
    ],
  });
  const failStats = useCrudStatCards({
    prefix: "/adm/login-fail-log",
    storageKey: "adm-login-fail-logs-stats",
    title: "失败尝试概览",
    unit: "条",
    cols: "sm:grid-cols-2 lg:grid-cols-4",
    buckets: [
      {
        key: "all",
        label: "全部失败",
        query: {},
        icon: <AlertTriangle size={20} />,
        clickable: false,
        footer: "当前列表可见范围",
      },
      {
        key: "bad_credentials",
        label: "账号或口令错误",
        query: { fail_reason: "bad_credentials" },
        icon: <KeyRound size={20} />,
        accent: "warn",
        footer: "点击只看账号或口令错误",
      },
      {
        key: "locked",
        label: "账号锁定",
        query: { fail_reason: "locked" },
        icon: <Lock size={20} />,
        accent: "danger",
        footer: "点击只看账号锁定",
      },
      {
        key: "disabled",
        label: "账号停用",
        query: { fail_reason: "disabled" },
        icon: <Ban size={20} />,
        accent: "danger",
        footer: "点击只看账号停用",
      },
    ],
  });
  const users = directory?.users ?? [];

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <PageHeader
        title="登录日志"
        subtitle="成功会话可联动查看账号人员与操作审计；失败尝试单独记录账号不存在、口令错误、锁定等结果。「未结束」不等于当前在线。"
      />
      {activeTab === "success" ? stats.statCards : failStats.statCards}
      <TabBar
        ariaLabel="登录日志类型"
        className="mb-4"
        items={LOGIN_LOG_TABS.map((option) => ({ key: option.value, label: option.label }))}
        value={activeTab}
        onChange={setActiveTab}
      />

      <div className={cn("min-h-0 flex-1 flex-col", activeTab === "success" ? "flex" : "hidden")}>
        <CrudPage<AdmLoginLogVo>
          title="登录日志"
          showHeader={false}
          prefix="/adm/login-log"
          exportEndpoint="/adm/login-log/export"
          columns={columns}
          fields={[]}
          itemLabel={(row) => row.id}
          defaultOrderBy="login_ms:desc"
          extraQuery={stats.extraQuery}
          onStatFiltersChange={stats.onStatFiltersChange}
          onResetFilters={stats.onResetFilters}
      extraFilterActive={stats.extraFilterActive}
          selectedRowId={selected?.id ?? null}
          onRowSelect={setSelected}
          filterBarExtra={
            <div className="flex shrink-0 items-center gap-1.5 text-[12px] text-muted">
              <span className="whitespace-nowrap">用户</span>
              <ManagedPicker<DirectoryUser>
                compact
                className="w-[210px]"
                value={userId}
                onChange={setUserId}
                items={users}
                rowId={(user) => user.id}
                rowLabel={(user) => user.nickName ? `${user.name}（${user.nickName}）` : user.name}
                rowSearchText={(user) => {
                  const person = personById.get(user.personId ?? "");
                  return [user.name, user.nickName, user.id, user.code, person?.name].filter(Boolean).join(" ");
                }}
                rowGroups={(user) => userOrgIds.get(user.id) ?? []}
                realms={activeRecords(directory?.realms).map((realm) => ({ id: realm.id, label: realm.name }))}
                rowRealms={rowRealms}
                treeNodeRealms={(node) => [...(orgRealmIds.get(node.id) ?? [])]}
                tree={(directory?.orgs ?? []).map((org) => ({ id: org.id, label: org.name, treeCode: org.treeCode }))}
                treeTitle="组织"
                title="选择用户"
                placeholder="全部用户"
                loading={directoryQuery.isLoading}
                emptyText="暂无可选用户"
                columns={[
                  { key: "name", label: "用户", render: (user) => <span className="font-medium text-ink">{user.name}</span> },
                  {
                    key: "person",
                    label: "人员",
                    render: (user) => {
                      const person = personById.get(user.personId ?? "");
                      return person ? person.name : "--";
                    },
                  },
                ]}
              />
            </div>
          }
          filters={[{ type: "keyword", placeholder: "搜索登录 IP" }]}
          canCreate={false}
          canEdit={false}
          canDelete={false}
          emptyDescription="还没有登录记录。登录一次后这里会出现一条。"
          toForm={() => ({})}
          toPayload={() => ({})}
          footerPanel={
            /* 列表与详情是上下两块结构、人员信息与会话操作是左右两块结构，两条隔离栏都要有
               （规范 §7）：上下那条由 CrudPage 统一给（按比例分配、随容器自适应，
               记在 adm-login-logs-footer-panel-ratio），左右这条在这里给，宽度记在本机，
               双击复位、方向键微调。 */
            <div className="flex min-h-0 flex-1 flex-col gap-4 lg:flex-row">
              <SplitPane
                storageKey="adm-login-logs.split"
                initial={300}
                min={220}
                max={480}
                label="调整人员信息栏宽度"
                className="gap-0"
                firstClassName="pr-3"
                first={<UserPersonDetail row={selected} directory={directory} />}
                second={<SessionOps row={selected} canRead={canReadOps} />}
              />
            </div>
          }
        />
      </div>

      <div className={cn("min-h-0 flex-1 flex-col", activeTab === "failure" ? "flex" : "hidden")}>
        <LoginFailLogsTable userById={userById} personById={personById} stats={failStats} />
      </div>
    </div>
  );
}
