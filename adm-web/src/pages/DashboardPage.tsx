import { useQueries, useQuery } from "@tanstack/react-query";
import { useMemo, type ReactNode } from "react";
import { Link, useNavigate } from "react-router-dom";
import { useAuth } from "@/auth/AuthContext";
import { SpecTable } from "@/components/SpecTable";
import {
  Badge,
  Button,
  EmptyState,
  ErrorBlock,
  PageHeader,
  Panel,
  Spinner,
  StatCard,
  StatCardRow,
} from "@/components/ui/primitives";
import {
  appApi,
  loginLogApi,
  menuApi,
  onlineUserApi,
  opLogApi,
  orgApi,
  permApi,
  personApi,
  realmApi,
  roleApi,
  userApi,
} from "@/lib/api";
import { useUserOptions } from "@/lib/queries";
import type { AdmLoginLogVo, AdmOpLogVo, Authz } from "@/lib/types";
import { cn, formatMs, shortId } from "@/lib/utils";
import {
  Activity,
  AppWindow,
  Ban,
  Building2,
  CheckCircle2,
  ChevronRight,
  Globe,
  KeyRound,
  ListTree,
  Lock,
  RefreshCw,
  ShieldCheck,
  UserRound,
  Users,
} from "lucide-react";

/**
 * adm 首页（治理工作台）：按本端业务写死，不再由后端首页配置驱动。
 *
 * 固定四段：治理对象统计卡（逐卡按已有 GET 权限显隐）→ 待办与风险 + 我的授权
 * → 最近登录 + 最近操作。所有数字都走各资源自己的 `search/page` 计数，
 * 与列表同源、天然按数据范围过滤；不新增聚合接口，也不依赖任何首页配置表。
 */

/** 最近活动条数：首页只做速览，完整筛选去对应日志页。 */
const RECENT_SIZE = 6;

const CLIENT_TYPE_LABELS: Record<string, string> = {
  web: "浏览器",
  ios: "iOS",
  android: "Android",
  pc: "桌面端",
  other: "其它",
};

function clientTypeLabel(clientType?: string): string {
  if (!clientType) return "浏览器";
  return CLIENT_TYPE_LABELS[clientType] ?? clientType;
}

interface GovernanceCardSpec {
  key: string;
  label: string;
  unit: string;
  hint: string;
  /** 任一前缀即可控制整张卡显隐（与 PAGE_PERMS 同口径）。 */
  urn: string;
  to: string;
  icon: ReactNode;
  count: () => Promise<number>;
}

const GOVERNANCE_CARDS: GovernanceCardSpec[] = [
  {
    key: "user",
    label: "用户账号",
    unit: "个",
    hint: "点击进入用户管理",
    urn: "GET:/adm/user",
    to: "/users",
    icon: <Users />,
    count: () => userApi.count(),
  },
  {
    key: "online",
    label: "在线会话",
    unit: "条",
    hint: "点击进入在线用户",
    urn: "GET:/adm/online-user/page",
    to: "/online-users",
    icon: <Activity />,
    count: async () => {
      const result = await onlineUserApi.page({ _page: 1, _size: 1 });
      const total = Number(result?.stats?.onlineTotal ?? 0);
      return Number.isFinite(total) ? total : 0;
    },
  },
  {
    key: "role",
    label: "角色",
    unit: "个",
    hint: "点击进入角色管理",
    urn: "GET:/adm/role",
    to: "/roles",
    icon: <ShieldCheck />,
    count: () => roleApi.count(),
  },
  {
    key: "org",
    label: "组织",
    unit: "个",
    hint: "点击进入组织管理",
    urn: "GET:/adm/org",
    to: "/orgs",
    icon: <Building2 />,
    count: () => orgApi.count(),
  },
  {
    key: "person",
    label: "人员",
    unit: "个",
    hint: "点击进入人员管理",
    urn: "GET:/adm/person",
    to: "/persons",
    icon: <UserRound />,
    count: () => personApi.count(),
  },
  {
    key: "realm",
    label: "领域",
    unit: "个",
    hint: "点击进入领域管理",
    urn: "GET:/adm/realm",
    to: "/realms",
    icon: <Globe />,
    count: () => realmApi.count(),
  },
  {
    key: "app",
    label: "应用",
    unit: "个",
    hint: "点击进入应用管理",
    urn: "GET:/adm/app",
    to: "/apps",
    icon: <AppWindow />,
    count: () => appApi.count(),
  },
  {
    key: "menu",
    label: "菜单",
    unit: "个",
    hint: "点击进入菜单管理",
    urn: "GET:/adm/menu",
    to: "/menus",
    icon: <ListTree />,
    count: () => menuApi.count(),
  },
  {
    key: "perm",
    label: "权限点",
    unit: "项",
    hint: "点击进入权限管理",
    urn: "GET:/adm/perm",
    to: "/permissions",
    icon: <KeyRound />,
    count: () => permApi.count(),
  },
];

interface UserRiskSpec {
  key: string;
  label: string;
  hint: string;
  /** Bean Searcher 查询条件（DB 列名 snake_case，与列表筛选同口径）。 */
  query: Record<string, boolean>;
  icon: ReactNode;
  tone: "warn" | "danger" | "neutral";
}

const USER_RISKS: UserRiskSpec[] = [
  {
    key: "initPswd",
    label: "初始口令未改",
    hint: "账号仍是管理员生成的初始口令，登录后必须先改口令。",
    query: { login_pswd_default: true },
    icon: <KeyRound size={17} />,
    tone: "warn",
  },
  {
    key: "locked",
    label: "已锁定账号",
    hint: "口令连续输错等触发自动锁定，需要管理员手工解锁。",
    query: { locked: true },
    icon: <Lock size={17} />,
    tone: "danger",
  },
  {
    key: "disabled",
    label: "已停用账号",
    hint: "停用后无法登录；确认不再使用时可以清理。",
    query: { enabled: false },
    icon: <Ban size={17} />,
    tone: "neutral",
  },
];

function AttentionRow({
  icon,
  tone,
  label,
  hint,
  value,
  to,
}: {
  icon: ReactNode;
  tone: "warn" | "danger" | "neutral";
  label: string;
  hint: string;
  value: ReactNode;
  to: string;
}) {
  const iconTone =
    tone === "danger"
      ? "bg-danger-soft text-danger"
      : tone === "warn"
        ? "bg-warn-soft text-warn"
        : "bg-sunken text-ink-soft";
  const valueTone =
    tone === "danger" ? "text-danger" : tone === "warn" ? "text-warn" : "text-ink";
  return (
    <Link
      to={to}
      className="flex items-center gap-3 rounded-xl border border-line bg-surface px-3 py-2.5 transition-colors hover:border-accent/40 hover:bg-sunken"
    >
      <span className={cn("flex size-9 shrink-0 items-center justify-center rounded-lg", iconTone)}>
        {icon}
      </span>
      <span className="min-w-0 flex-1">
        <span className="block text-[13px] font-medium text-ink">{label}</span>
        <span className="mt-0.5 block text-[12px] leading-relaxed text-muted">{hint}</span>
      </span>
      <span className={cn("tnum shrink-0 text-[20px] font-semibold", valueTone)}>{value}</span>
      <ChevronRight size={15} className="shrink-0 text-muted" />
    </Link>
  );
}

function AuthzMetric({ label, value, unit }: { label: string; value: number; unit: string }) {
  return (
    <div className="rounded-lg border border-line px-3 py-2">
      <div className="text-[11.5px] text-muted">{label}</div>
      <div className="mt-1 flex items-baseline gap-1">
        <span className="tnum text-[19px] leading-none font-semibold text-ink">{value}</span>
        <span className="text-[11.5px] text-muted">{unit}</span>
      </div>
    </div>
  );
}

export function DashboardPage() {
  const navigate = useNavigate();
  const { session, authz, authzError, authzLoading, refreshAuthz, hasPerm } = useAuth<Authz>();

  // 权限信息未就绪或刷新失败时一律 fail closed：不抢跑业务查询、不展示卡片。
  const authzUsable = Boolean(authz) && !authzError;
  const can = (urn: string) => authzUsable && hasPerm(urn);
  const canUser = can("GET:/adm/user");
  const canLoginLog = can("GET:/adm/login-log");
  const canOpLog = can("GET:/adm/op-log");

  const visibleCards = GOVERNANCE_CARDS.filter((card) => can(card.urn));

  const countQueries = useQueries({
    queries: visibleCards.map((card) => ({
      queryKey: ["adm-home", "count", card.key],
      queryFn: card.count,
      enabled: authzUsable,
      staleTime: 30_000,
      retry: 0,
    })),
  });

  const riskQueries = useQueries({
    queries: USER_RISKS.map((risk) => ({
      queryKey: ["adm-home", "user-risk", risk.key],
      queryFn: () => userApi.count(risk.query),
      enabled: canUser,
      staleTime: 30_000,
      retry: 0,
    })),
  });

  // 登录日志的用户名走 login-log 自己的用户目录（同登录日志权限），不额外要求用户管理权限。
  const directoryQuery = useQuery({
    queryKey: ["/adm/login-log", "user-directory"],
    queryFn: loginLogApi.userDirectory,
    enabled: canLoginLog,
    staleTime: 60_000,
    retry: 0,
  });
  const usersQuery = useUserOptions(canUser);

  const loginQuery = useQuery({
    queryKey: ["adm-home", "recent-login", RECENT_SIZE],
    queryFn: () =>
      loginLogApi.searchPage({ _page: 1, _size: RECENT_SIZE, _orderBy: "login_ms:desc" }),
    enabled: canLoginLog,
    staleTime: 15_000,
    retry: 0,
  });
  const opQuery = useQuery({
    queryKey: ["adm-home", "recent-op", RECENT_SIZE],
    queryFn: () => opLogApi.searchPage({ _page: 1, _size: RECENT_SIZE, _orderBy: "create_ms:desc" }),
    enabled: canOpLog,
    staleTime: 15_000,
    retry: 0,
  });

  const userNameById = useMemo(() => {
    const map = new Map<string, string>();
    for (const user of directoryQuery.data?.users ?? []) map.set(user.id, user.name);
    for (const user of usersQuery.data ?? []) map.set(user.id, user.name);
    return map;
  }, [directoryQuery.data, usersQuery.data]);
  const nameOf = (id?: string) => (id ? (userNameById.get(id) ?? shortId(id)) : "--");

  const roles = authz?.roles ?? [];
  const scopes = authz?.scopes ?? [];
  const scopeCount = (type: string) => scopes.filter((scope) => scope.scopeType === type).length;
  const scopeLabel = (type: string) => {
    const count = scopeCount(type);
    return count > 0 ? `${count} 个` : "全量";
  };

  const refreshing =
    countQueries.some((query) => query.isFetching) ||
    riskQueries.some((query) => query.isFetching) ||
    loginQuery.isFetching ||
    opQuery.isFetching ||
    directoryQuery.isFetching ||
    usersQuery.isFetching;

  const refreshAll = () => {
    void refreshAuthz();
    for (const query of countQueries) void query.refetch();
    for (const query of riskQueries) void query.refetch();
    void directoryQuery.refetch();
    void usersQuery.refetch();
    void loginQuery.refetch();
    void opQuery.refetch();
  };

  const header = (
    <PageHeader
      title={session?.nickName || session?.name ? `你好，${session.nickName || session.name}` : "治理工作台"}
      subtitle="治理工作台：账号、组织、角色与权限的日常总览，计数与列表按当前账号的数据范围由服务端实时统计。"
      actions={
        <>
          {session?.loginPswdDefault && <Badge tone="warn">初始口令</Badge>}
          <Button size="md" icon={<RefreshCw size={14} />} loading={refreshing} onClick={refreshAll}>
            刷新
          </Button>
        </>
      }
    />
  );

  if (authzLoading && !authz) {
    return (
      <div>
        {header}
        <Panel>
          <Spinner label="正在加载权限信息…" />
        </Panel>
      </div>
    );
  }

  if (!authz) {
    return (
      <div>
        {header}
        <Panel>
          <ErrorBlock
            title="权限信息加载失败"
            error={new Error(authzError ?? "没有取到当前账号的权限信息，请重新登录后再试。")}
            onRetry={() => void refreshAuthz()}
          />
        </Panel>
      </div>
    );
  }

  const loginLogs = loginQuery.data?.list ?? [];
  const opLogs = opQuery.data?.list ?? [];
  const allRisksClear = canUser && riskQueries.every((query) => query.data === 0);
  const hasAnyContent = visibleCards.length > 0 || canUser || canLoginLog || canOpLog;

  return (
    <div>
      {header}

      {authzError && (
        <div className="mb-4 rounded-xl border border-danger/25 bg-danger-soft px-3.5 py-3 text-[12.5px] leading-relaxed text-danger">
          权限信息刷新失败：{authzError}。可在
          <button type="button" className="mx-1 underline underline-offset-2" onClick={() => void refreshAuthz()}>
            这里重试
          </button>
          ，或检查 adm-svr 是否可用。
        </div>
      )}

      {visibleCards.length > 0 && (
        <StatCardRow storageKey="adm-home-governance" title="治理对象总览">
          {visibleCards.map((card, index) => {
            const query = countQueries[index];
            return (
              <StatCard
                key={card.key}
                label={card.label}
                value={query?.isError ? "--" : (query?.data ?? "…")}
                suffix={card.unit}
                icon={card.icon}
                footer={query?.isError ? "读取失败，点刷新重试" : card.hint}
                onPress={() => navigate(card.to)}
              />
            );
          })}
        </StatCardRow>
      )}

      <div className={cn("grid gap-4", canUser && "xl:grid-cols-2")}>
        {canUser && (
          <Panel title="待办与风险" description="账号治理里需要管理员跟进的几类账号。">
            <div className="space-y-2">
              {USER_RISKS.map((risk, index) => {
                const query = riskQueries[index];
                const count = query?.data;
                const active = typeof count === "number" && count > 0;
                return (
                  <AttentionRow
                    key={risk.key}
                    icon={risk.icon}
                    tone={active ? risk.tone : "neutral"}
                    label={risk.label}
                    hint={risk.hint}
                    value={query?.isError ? "--" : (count ?? "…")}
                    to="/users"
                  />
                );
              })}
              {allRisksClear && (
                <p className="flex items-center gap-1.5 pt-1 text-[12px] text-success">
                  <CheckCircle2 size={14} /> 账号状态良好：没有初始口令未改、被锁定或已停用的账号。
                </p>
              )}
            </div>
          </Panel>
        )}

        <Panel
          title="我的授权"
          description="来自当前登录会话；功能权限看角色菜单与权限点，可见范围单独控制能看、能进哪些数据。"
        >
          <div className="space-y-3.5">
            <div>
              <div className="mb-1.5 text-[11.5px] text-muted">当前角色</div>
              <div className="flex flex-wrap gap-1.5">
                {roles.length > 0 ? (
                  roles.map((role) => (
                    <Badge key={role.id} tone="accent">
                      {role.name}
                    </Badge>
                  ))
                ) : (
                  <span className="text-[12.5px] text-muted">未分配角色</span>
                )}
              </div>
            </div>
            <div className="grid grid-cols-3 gap-2">
              <AuthzMetric label="权限点" value={authz.perms.length} unit="项" />
              <AuthzMetric label="接口 URN" value={authz.permUrns.length} unit="条" />
              <AuthzMetric label="可见菜单" value={authz.menus.length} unit="个" />
            </div>
            <div className="rounded-lg bg-sunken px-3 py-2.5 text-[12px] leading-relaxed text-muted">
              <span className="font-medium text-ink-soft">可见范围</span>：领域 {scopeLabel("realm")} · 组织{" "}
              {scopeLabel("org")} · 应用 {scopeLabel("app")}
              <p className="mt-1">
                按角色取并集；某一维度没有配置范围时该维度全量可见。可见范围只决定能看、能进哪些领域、组织、应用，功能权限仍由角色菜单与权限点决定。
              </p>
            </div>
            {session?.loginPswdDefault && (
              <div className="flex items-center gap-2 rounded-lg border border-warn/30 bg-warn-soft px-3 py-2 text-[12px] text-warn">
                <KeyRound size={14} className="shrink-0" />
                <span className="min-w-0 flex-1">当前账号仍是管理员生成的初始口令，请尽快修改。</span>
                <Link to="/profile" className="shrink-0 font-medium underline underline-offset-2">
                  去修改
                </Link>
              </div>
            )}
          </div>
        </Panel>
      </div>

      {(canLoginLog || canOpLog) && (
        <div className={cn("mt-4 grid gap-4", canLoginLog && canOpLog && "xl:grid-cols-2")}>
          {canLoginLog && (
            <section className="flex min-h-0 flex-col overflow-hidden rounded-[14px] border border-line bg-surface shadow-panel">
              <header className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-line px-4 py-2.5">
                <div className="min-w-0">
                  <h2 className="text-[13px] font-semibold text-ink">最近登录</h2>
                  <p className="mt-0.5 text-[11px] text-muted">最新 {RECENT_SIZE} 条登录记录，按登录时间倒序。</p>
                </div>
                <Link
                  to="/login-logs"
                  className="inline-flex shrink-0 items-center gap-1 text-[12px] font-medium text-accent hover:underline"
                >
                  全部登录日志 <ChevronRight size={13} />
                </Link>
              </header>
              <SpecTable<AdmLoginLogVo>
                pageKey="adm-home-recent-login"
                minWidth={420}
                sortable={false}
                seq={false}
                autoSelect={false}
                autoExport={false}
                tools={["refresh"]}
                columns={[
                  {
                    title: "登录时间",
                    dataIndex: "loginMs",
                    render: (_value, log) => (
                      <span className="tnum whitespace-nowrap text-ink-soft">{formatMs(log.loginMs)}</span>
                    ),
                  },
                  {
                    title: "用户",
                    dataIndex: "userId",
                    ellipsis: true,
                    render: (_value, log) => (
                      <span className="text-ink-soft">{log.userId ? nameOf(log.userId) : "--"}</span>
                    ),
                  },
                  {
                    title: "客户端",
                    dataIndex: "clientType",
                    render: (_value, log) => (
                      <span className="text-ink-soft">{clientTypeLabel(log.clientType)}</span>
                    ),
                  },
                  {
                    title: "登录 IP",
                    dataIndex: "loginIp",
                    render: (_value, log) => (
                      <span className="font-mono text-[11px] text-muted">{log.loginIp}</span>
                    ),
                  },
                ]}
                dataSource={loginLogs}
                rowKey="id"
                loading={loginQuery.isLoading}
                onReload={() => void loginQuery.refetch()}
                locale={{
                  emptyText: loginQuery.isError ? (
                    "请求失败，表头与工具条保留，可直接刷新重试"
                  ) : (
                    <EmptyState title="还没有登录记录" description="账号第一次登录后会出现在这里。" />
                  ),
                }}
              />
            </section>
          )}

          {canOpLog && (
            <section className="flex min-h-0 flex-col overflow-hidden rounded-[14px] border border-line bg-surface shadow-panel">
              <header className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-line px-4 py-2.5">
                <div className="min-w-0">
                  <h2 className="text-[13px] font-semibold text-ink">最近操作</h2>
                  <p className="mt-0.5 text-[11px] text-muted">最新 {RECENT_SIZE} 条操作审计，按操作时间倒序。</p>
                </div>
                <Link
                  to="/op-logs"
                  className="inline-flex shrink-0 items-center gap-1 text-[12px] font-medium text-accent hover:underline"
                >
                  全部操作日志 <ChevronRight size={13} />
                </Link>
              </header>
              <SpecTable<AdmOpLogVo>
                pageKey="adm-home-recent-op"
                minWidth={420}
                sortable={false}
                seq={false}
                autoSelect={false}
                autoExport={false}
                tools={["refresh"]}
                columns={[
                  {
                    title: "操作时间",
                    dataIndex: "createMs",
                    render: (_value, log) => (
                      <span className="tnum whitespace-nowrap text-ink-soft">{formatMs(log.createMs)}</span>
                    ),
                  },
                  {
                    title: "用户",
                    dataIndex: "userId",
                    ellipsis: true,
                    render: (_value, log) => <span className="text-ink-soft">{nameOf(log.userId)}</span>,
                  },
                  {
                    title: "操作",
                    dataIndex: "opTitle",
                    ellipsis: true,
                    render: (_value, log) => <span className="text-ink">{log.opTitle}</span>,
                  },
                  {
                    title: "访问路径",
                    dataIndex: "opUrn",
                    ellipsis: true,
                    render: (_value, log) => (
                      <span className="font-mono text-[11px] text-muted">{log.opUrn}</span>
                    ),
                  },
                ]}
                dataSource={opLogs}
                rowKey="id"
                loading={opQuery.isLoading}
                onReload={() => void opQuery.refetch()}
                locale={{
                  emptyText: opQuery.isError ? (
                    "请求失败，表头与工具条保留，可直接刷新重试"
                  ) : (
                    <EmptyState title="还没有操作记录" description="口令校验等审计写入后会出现在这里。" />
                  ),
                }}
              />
            </section>
          )}
        </div>
      )}

      {!hasAnyContent && (
        <Panel>
          <EmptyState
            title="当前账号没有可展示的治理数据"
            description="首页按角色菜单与权限点展示；请联系管理员为你的角色分配相应权限。"
          />
        </Panel>
      )}
    </div>
  );
}