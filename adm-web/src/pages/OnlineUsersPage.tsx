import { useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Activity, Clock3, LogOut, Power, RefreshCw, Settings2, Users } from "lucide-react";
import {
  Badge,
  Button,
  EmptyState,
  ErrorBlock,
  PageHeader,
  Pagination,
  SearchInput,
  Select,
  Spinner,
  StatCard,
  Switch,
} from "@/components/ui/primitives";
import { Drawer, Modal, useConfirm, useToast } from "@/components/ui/overlay";
import { useAuth } from "@/auth/AuthContext";
import { onlineUserApi, opLogApi } from "@/lib/api";
import type { AdmOnlineStatsVo, AdmOnlineUserVo, AdmOpLogVo } from "@/lib/types";
import { cn, formatMs, shortId } from "@/lib/utils";

const CLIENT_TYPE_LABELS: Record<string, string> = {
  web: "浏览器",
  ios: "iOS",
  android: "Android",
  pc: "桌面端",
  other: "其它",
};

const CLIENT_TYPE_OPTIONS = Object.entries(CLIENT_TYPE_LABELS).map(([value, label]) => ({
  value,
  label,
}));

const PAGE_SIZE = 20;
/** 自动刷新间隔：与登录日志页联动审计的刷新节奏保持一致 */
const REFRESH_MS = 10_000;
const OPS_PAGE_SIZE = 10;

function clientTypeLabel(clientType?: string): string {
  if (!clientType) return "未知端";
  return CLIENT_TYPE_LABELS[clientType] ?? clientType;
}

/** 「3 分钟前」这种相对时间；超过一天直接给日期，避免「1439 分钟前」 */
function relative(ms: number, now: number): string {
  const diff = now - ms;
  if (!Number.isFinite(ms) || ms <= 0) return "--";
  if (diff < 0) return "刚刚";
  const seconds = Math.floor(diff / 1000);
  if (seconds < 60) return `${seconds} 秒前`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} 分钟前`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} 小时前`;
  return formatMs(ms);
}

/** 空闲剩余：到点后网关就不再认这条会话，结算任务随后补写结束时间 */
function remaining(expireMs: number, now: number): { text: string; tone: "success" | "warn" | "danger" | "neutral" } {
  if (!Number.isFinite(expireMs) || expireMs <= 0) {
    return { text: "未知", tone: "neutral" };
  }
  const left = expireMs - now;
  if (left <= 0) return { text: "已超时，待结算", tone: "danger" };
  const seconds = Math.floor(left / 1000);
  if (seconds < 60) return { text: `${seconds} 秒`, tone: "danger" };
  const minutes = Math.floor(seconds / 60);
  if (minutes < 5) return { text: `${minutes} 分 ${seconds % 60} 秒`, tone: "warn" };
  if (minutes < 60) return { text: `${minutes} 分钟`, tone: "success" };
  const hours = Math.floor(minutes / 60);
  return { text: `${hours} 小时 ${minutes % 60} 分`, tone: "success" };
}

/** 上限展示：0 是「不限制」，不要显示成 0 条 */
function limitText(value: string | undefined): string {
  const number = Number(value ?? 0);
  return number > 0 ? String(number) : "不限制";
}

/** 上限卡片脚注：已用 / 上限；不限制时只报当前值 */
function limitFooter(current: number, limit: string | undefined): string {
  const number = Number(limit ?? 0);
  if (number <= 0) return "当前未设上限，可在右上角设置";
  const percent = Math.min(100, Math.round((current / number) * 100));
  return `已用 ${current} / ${number}（${percent}%）`;
}

/** 会话操作审计：只按会话号精确关联，权限沿用操作日志 */
function SessionOps({ sessionId, canRead }: { sessionId: string; canRead: boolean }) {
  const query = useQuery({
    queryKey: ["online-user", "ops", sessionId],
    queryFn: () =>
      opLogApi.searchPage({
        login_log_id: sessionId,
        _page: 1,
        _size: OPS_PAGE_SIZE,
        _orderBy: "create_ms:desc",
      }),
    enabled: canRead && Boolean(sessionId),
    staleTime: 10_000,
  });

  if (!canRead) {
    return (
      <EmptyState
        title="无操作日志查看权限"
        description="如需查看这次登录产生的操作，请授予操作日志只读权限。"
      />
    );
  }
  if (query.isLoading) return <Spinner label="操作记录加载中…" />;
  if (query.isError) {
    return (
      <ErrorBlock
        title="操作记录加载失败"
        error={query.error instanceof Error ? query.error : new Error("查询失败")}
        onRetry={() => void query.refetch()}
      />
    );
  }
  const logs = query.data?.list ?? [];
  const total = Number(query.data?.total ?? 0);
  if (logs.length === 0) {
    return (
      <EmptyState
        title="这次登录暂无操作审计"
        description="只记录口令校验等少量审计，普通增删改尚未全部写入操作日志。"
      />
    );
  }
  return (
    <div className="space-y-2">
      {logs.map((log: AdmOpLogVo) => (
        <div
          key={log.id}
          className="rounded-lg border border-line bg-sunken/40 px-2.5 py-2 text-[11.5px]"
        >
          <div className="flex items-center justify-between gap-2">
            <span className="truncate font-medium text-ink" title={log.opTitle}>
              {log.opTitle}
            </span>
            <span className="shrink-0 text-muted">{formatMs(log.createMs)}</span>
          </div>
          <div className="mt-1 truncate font-mono text-[10.5px] text-muted" title={log.opUrn}>
            {log.opUrn}
          </div>
        </div>
      ))}
      {total > logs.length && (
        <p className="text-[11px] text-muted">仅显示最近 {logs.length} 条，共 {total} 条。</p>
      )}
    </div>
  );
}

/** 会话详情抽屉：账号、设备、时间线 + 该会话的操作审计 */
function SessionDrawer({
  row,
  now,
  canReadOps,
  canKick,
  canEditLimit,
  kicking,
  onClose,
  onKick,
  onKickUser,
  onUserLimit,
}: {
  row: AdmOnlineUserVo | null;
  now: number;
  canReadOps: boolean;
  canKick: boolean;
  canEditLimit: boolean;
  kicking: boolean;
  onClose: () => void;
  onKick: (row: AdmOnlineUserVo) => void;
  onKickUser: (row: AdmOnlineUserVo) => void;
  onUserLimit: (row: AdmOnlineUserVo) => void;
}) {
  const left = row ? remaining(Number(row.expireMs), now) : null;
  return (
    <Drawer
      open={Boolean(row)}
      onClose={onClose}
      title={row ? (row.userName ?? `会话 #${shortId(row.id)}`) : "会话详情"}
      description="在线判定以网关活跃键为准；空闲到期后网关立即拒绝该令牌。"
      width="w-full max-w-[520px]"
      footer={
        row && canKick ? (
          <>
            {row.userId && canEditLimit && (
              <Button variant="ghost" onClick={() => onUserLimit(row)} icon={<Settings2 size={14} />}>
                专属上限
              </Button>
            )}
            {row.userId && (
              <Button variant="ghost" onClick={() => onKickUser(row)} disabled={kicking}>
                该账号全部下线
              </Button>
            )}
            <Button variant="danger" onClick={() => onKick(row)} disabled={kicking} icon={<LogOut size={14} />}>
              强制下线
            </Button>
          </>
        ) : null
      }
    >
      {row && (
        <div className="space-y-4">
          <section className="grid grid-cols-[76px_minmax(0,1fr)] gap-x-2 gap-y-2 text-[12px]">
            <span className="text-muted">登录账号</span>
            <span className="break-all text-ink-soft">
              {row.userName ?? "--"}
              {row.nickName ? `（${row.nickName}）` : ""}
            </span>
            <span className="text-muted">用户 ID</span>
            <span className="font-mono text-[11px] text-ink-soft">{row.userId ?? "--"}</span>
            <span className="text-muted">客户端</span>
            <span className="text-ink-soft">{clientTypeLabel(row.clientType)}</span>
            <span className="text-muted">设备标识</span>
            <span className="font-mono text-[11px] text-ink-soft">{row.deviceId ?? "--"}</span>
            <span className="text-muted">登录 IP</span>
            <span className="font-mono text-[11px] text-ink-soft">{row.loginIp}</span>
            <span className="text-muted">登录时间</span>
            <span className="text-ink-soft">{formatMs(row.loginMs)}</span>
            <span className="text-muted">最后活跃</span>
            <span className="text-ink-soft">
              {relative(Number(row.lastActiveMs), now)}
              <span className="ml-1.5 text-[11px] text-muted">{formatMs(row.lastActiveMs)}</span>
            </span>
            <span className="text-muted">空闲剩余</span>
            <span className="text-ink-soft">
              {left?.text}
              {Number(row.idleMs) > 0 && (
                <span className="ml-1.5 text-[11px] text-muted">
                  空闲上限 {Math.max(1, Math.round(Number(row.idleMs) / 60000))} 分钟
                </span>
              )}
            </span>
            <span className="text-muted">本账号上限</span>
            <span className="text-ink-soft">
              {limitText(row.maxOnlinePerUser)}
              <Badge tone={row.perUserLimitCustom ? "accent" : "neutral"} className="ml-1.5">
                {row.perUserLimitCustom ? "专属" : "全局默认"}
              </Badge>
            </span>
            <span className="text-muted">会话 ID</span>
            <span className="font-mono text-[11px] text-ink-soft">{row.id}</span>
          </section>

          <section className="border-t border-line pt-3">
            <h3 className="mb-2 text-[12.5px] font-semibold text-ink">该会话的操作</h3>
            <SessionOps sessionId={row.id} canRead={canReadOps} />
          </section>
        </div>
      )}
    </Drawer>
  );
}

/** 上限设置：两个 0 表示不限制 */
function LimitModal({
  open,
  stats,
  saving,
  onClose,
  onSave,
}: {
  open: boolean;
  stats?: AdmOnlineStatsVo;
  saving: boolean;
  onClose: () => void;
  onSave: (total: number, perUser: number) => void;
}) {
  const [total, setTotal] = useState("0");
  const [perUser, setPerUser] = useState("0");
  const [error, setError] = useState<string | null>(null);

  // 每次打开都从服务端当前值回填，避免上次未保存的输入残留
  useEffect(() => {
    if (!open) return;
    setTotal(String(Number(stats?.maxOnlineTotal ?? 0)));
    setPerUser(String(Number(stats?.maxOnlinePerUser ?? 0)));
    setError(null);
  }, [open, stats?.maxOnlineTotal, stats?.maxOnlinePerUser]);

  const submit = () => {
    const totalValue = Number(total);
    const perUserValue = Number(perUser);
    if (!Number.isInteger(totalValue) || totalValue < 0) {
      setError("全局上限必须是不小于 0 的整数");
      return;
    }
    if (!Number.isInteger(perUserValue) || perUserValue < 0) {
      setError("单账号上限必须是不小于 0 的整数");
      return;
    }
    if (totalValue > 0 && perUserValue > totalValue) {
      setError("单账号上限不能大于全局上限，否则全局先拦住，单账号规则形同虚设");
      return;
    }
    setError(null);
    onSave(totalValue, perUserValue);
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="同时在线数上限"
      description="0 表示不限制。全局超限拒绝新登录；单账号超限顶掉该账号最早的会话。"
      width="max-w-[440px]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            取消
          </Button>
          <Button variant="primary" onClick={submit} loading={saving}>
            保存
          </Button>
        </>
      }
    >
      <div className="space-y-3">
        <label className="block">
          <span className="mb-1 block text-[12px] text-muted">全局同时在线会话数</span>
          <input
            value={total}
            onChange={(event) => setTotal(event.target.value.trim())}
            inputMode="numeric"
            className="h-9 w-full rounded-lg border border-line-strong bg-surface px-2.5 text-[13px] text-ink focus:border-accent focus:outline-none"
          />
          <span className="mt-1 block text-[11px] text-muted">所有账号合计；0 = 不限制</span>
        </label>
        <label className="block">
          <span className="mb-1 block text-[12px] text-muted">单账号同时在线会话数</span>
          <input
            value={perUser}
            onChange={(event) => setPerUser(event.target.value.trim())}
            inputMode="numeric"
            className="h-9 w-full rounded-lg border border-line-strong bg-surface px-2.5 text-[13px] text-ink focus:border-accent focus:outline-none"
          />
          <span className="mt-1 block text-[11px] text-muted">
            超限顶掉最早会话，不拒绝登录；0 = 不限制
          </span>
        </label>
        {error && (
          <p role="alert" className="rounded-lg bg-danger/10 px-2.5 py-2 text-[11.5px] text-danger">
            {error}
          </p>
        )}
      </div>
    </Modal>
  );
}

/** 账号专属上限：设置数字，或清空回到全局默认 */
function UserLimitModal({
  row,
  saving,
  onClose,
  onSave,
}: {
  row: AdmOnlineUserVo | null;
  saving: boolean;
  onClose: () => void;
  onSave: (userId: string, value: number | null) => void;
}) {
  const userId = row?.userId ?? null;
  const query = useQuery({
    queryKey: ["online-user", "user-limit", userId],
    queryFn: () => onlineUserApi.userLimit(userId as string),
    enabled: Boolean(userId),
    staleTime: 0,
  });
  const [value, setValue] = useState("0");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!userId) return;
    setValue(String(Number(query.data?.maxOnlinePerUser ?? 0)));
    setError(null);
    // 每次打开都用服务端当前值回填；refetch 后也要跟上
  }, [userId, query.dataUpdatedAt]);

  const submit = (clear: boolean) => {
    if (!userId) return;
    if (!clear) {
      const parsed = Number(value);
      if (!Number.isInteger(parsed) || parsed < 0) {
        setError("必须是不小于 0 的整数；0 = 该账号不限制");
        return;
      }
    }
    setError(null);
    onSave(userId, clear ? null : Number(value));
  };

  const inherited = query.data?.inherited ?? true;
  return (
    <Modal
      open={Boolean(row)}
      onClose={onClose}
      title="账号专属上限"
      description={row ? `${row.userName ?? row.userId ?? "--"} 的同时在线会话数上限` : undefined}
      width="max-w-[420px]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            取消
          </Button>
          {!inherited && (
            <Button variant="ghost" onClick={() => submit(true)} loading={saving}>
              恢复全局默认
            </Button>
          )}
          <Button variant="primary" onClick={() => submit(false)} loading={saving}>
            保存
          </Button>
        </>
      }
    >
      {query.isLoading ? (
        <Spinner label="读取当前上限…" />
      ) : query.isError ? (
        <ErrorBlock
          title="读取失败"
          error={query.error instanceof Error ? query.error : new Error("查询失败")}
          onRetry={() => void query.refetch()}
        />
      ) : (
        <div className="space-y-2">
          <label className="block">
            <span className="mb-1 block text-[12px] text-muted">该账号同时在线会话数</span>
            <input
              value={value}
              onChange={(event) => setValue(event.target.value.trim())}
              inputMode="numeric"
              className="h-9 w-full rounded-lg border border-line-strong bg-surface px-2.5 text-[13px] text-ink focus:border-accent focus:outline-none"
            />
            <span className="mt-1 block text-[11px] text-muted">
              超限顶掉该账号最早的会话；0 = 该账号不限制
            </span>
          </label>
          <p className="text-[11.5px] text-muted">
            {inherited
              ? `当前继承全局默认 ${limitText(query.data?.maxOnlinePerUser)}，保存后即为该账号单独指定。`
              : "该账号已有专属上限；点「恢复全局默认」可以删掉这条配置。"}
          </p>
          {error && (
            <p role="alert" className="rounded-lg bg-danger/10 px-2.5 py-2 text-[11.5px] text-danger">
              {error}
            </p>
          )}
        </div>
      )}
    </Modal>
  );
}

export function OnlineUsersPage() {
  const { hasPerm } = useAuth();
  const toast = useToast();
  const confirm = useConfirm();

  const canKick = hasPerm("DELETE:/adm/online-user");
  const canEditLimit = hasPerm("PUT:/adm/online-user/limit");
  const canReadOps = hasPerm("GET:/adm/op-log/search/page");

  const [keywordDraft, setKeywordDraft] = useState("");
  const [keyword, setKeyword] = useState("");
  const [clientType, setClientType] = useState("");
  const [page, setPage] = useState(1);
  const [autoRefresh, setAutoRefresh] = useState(true);
  const [selected, setSelected] = useState<AdmOnlineUserVo | null>(null);
  const [limitOpen, setLimitOpen] = useState(false);
  const [limitUser, setLimitUser] = useState<AdmOnlineUserVo | null>(null);
  const [busy, setBusy] = useState(false);
  // 空闲剩余要自己走秒：接口 10 秒刷一次，倒计时不能跟着跳
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, []);

  const query = useQuery({
    queryKey: ["online-user", keyword, clientType, page],
    queryFn: () =>
      onlineUserApi.page({
        keyword: keyword || undefined,
        clientType: clientType || undefined,
        page,
        size: PAGE_SIZE,
      }),
    staleTime: 5_000,
    refetchInterval: autoRefresh ? REFRESH_MS : false,
  });

  const stats = query.data?.stats;
  const rows = query.data?.page.list ?? [];
  const total = Number(query.data?.page.total ?? 0);

  // 刷新后用最新数据替换抽屉里的快照。
  // 注意：rows 只是「当前一页」，找不到不代表会话已下线（可能被新会话挤到别的页），
  // 所以这里不做自动关闭——误关抽屉会让正在看操作审计的人丢掉上下文。
  useEffect(() => {
    if (!selected) return;
    const latest = rows.find((row) => row.id === selected.id);
    if (latest) setSelected(latest);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [query.dataUpdatedAt]);

  const clientCounts = useMemo(
    () => (stats?.clientCounts ?? []).map((item) => `${clientTypeLabel(item.clientType)} ${item.count}`),
    [stats?.clientCounts],
  );

  const applyKeyword = (value?: string) => {
    setKeyword((value ?? keywordDraft).trim());
    setPage(1);
  };

  const refresh = async () => {
    setNow(Date.now());
    await query.refetch();
  };

  const kick = async (row: AdmOnlineUserVo) => {
    const ok = await confirm({
      title: "强制该会话下线？",
      description: `账号 ${row.userName ?? row.userId ?? "--"} 的这条会话会立即失效，用户需要重新登录。`,
      tone: "danger",
      confirmText: "强制下线",
    });
    if (!ok) return;
    setBusy(true);
    try {
      const kicked = await onlineUserApi.kick(row.id);
      if (kicked) {
        toast.success("已强制下线", `${row.userName ?? "该账号"} · 会话 ${shortId(row.id)}`);
      } else {
        toast.info("会话已经结束", "可能刚好被顶号或空闲超时，刷新即可。");
      }
      setSelected(null);
      await query.refetch();
    } catch (error) {
      toast.error("强制下线失败", error instanceof Error ? error.message : undefined);
    } finally {
      setBusy(false);
    }
  };

  const kickUser = async (row: AdmOnlineUserVo) => {
    if (!row.userId) return;
    const ok = await confirm({
      title: "让该账号全部下线？",
      description: `账号 ${row.userName ?? row.userId} 当前所有在线会话都会失效。`,
      tone: "danger",
      confirmText: "全部下线",
    });
    if (!ok) return;
    setBusy(true);
    try {
      const count = await onlineUserApi.kickUser(row.userId);
      toast.success("已全部下线", `共结束 ${Number(count ?? 0)} 个会话`);
      setSelected(null);
      await query.refetch();
    } catch (error) {
      toast.error("操作失败", error instanceof Error ? error.message : undefined);
    } finally {
      setBusy(false);
    }
  };

  const saveLimit = async (totalValue: number, perUserValue: number) => {
    setBusy(true);
    try {
      const saved = await onlineUserApi.saveLimit({
        maxOnlineTotal: totalValue,
        maxOnlinePerUser: perUserValue,
      });
      toast.success(
        "已保存",
        `全局 ${limitText(saved?.maxOnlineTotal)} · 单账号 ${limitText(saved?.maxOnlinePerUser)}`,
      );
      setLimitOpen(false);
      await query.refetch();
    } catch (error) {
      toast.error("保存失败", error instanceof Error ? error.message : undefined);
    } finally {
      setBusy(false);
    }
  };

  const saveUserLimit = async (userId: string, value: number | null) => {
    setBusy(true);
    try {
      const saved = await onlineUserApi.saveUserLimit(userId, value);
      toast.success(
        value === null ? "已恢复全局默认" : "已保存",
        saved ? `${saved.userId} · ${limitText(saved.maxOnlinePerUser)}` : undefined,
      );
      setLimitUser(null);
      await query.refetch();
    } catch (error) {
      toast.error("保存失败", error instanceof Error ? error.message : undefined);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <PageHeader
        title="在线用户"
        subtitle="在线 = 网关活跃键仍在的会话。空闲到期后网关立即拒绝该令牌，结算任务随后补写登录日志的结束时间。"
        actions={
          <>
            <div className="flex items-center gap-1.5 text-[11.5px] text-muted">
              <span>自动刷新</span>
              <Switch
                size="sm"
                checked={autoRefresh}
                onChange={setAutoRefresh}
                label="自动刷新"
                onText="开"
                offText="关"
              />
            </div>
            <Button size="sm" variant="ghost" icon={<RefreshCw size={13} />} onClick={() => void refresh()}>
              刷新
            </Button>
            {canEditLimit && (
              <Button
                size="sm"
                variant="secondary"
                icon={<Settings2 size={13} />}
                disabled={!stats}
                onClick={() => setLimitOpen(true)}
              >
                上限设置
              </Button>
            )}
          </>
        }
      />

      <div className="mb-4 grid shrink-0 grid-cols-2 gap-3 lg:grid-cols-4">
        <StatCard
          label="在线会话"
          value={Number(stats?.onlineTotal ?? 0)}
          suffix="条"
          icon={<Activity size={15} />}
          footer={limitFooter(Number(stats?.onlineTotal ?? 0), stats?.maxOnlineTotal)}
        />
        <StatCard
          label="在线账号"
          value={Number(stats?.onlineUsers ?? 0)}
          suffix="个"
          icon={<Users size={15} />}
          footer={clientCounts.length ? clientCounts.join(" · ") : "暂无在线会话"}
        />
        <StatCard
          label="全局上限"
          value={limitText(stats?.maxOnlineTotal)}
          suffix={Number(stats?.maxOnlineTotal ?? 0) > 0 ? "条" : undefined}
          icon={<Power size={15} />}
          accent={Number(stats?.maxOnlineTotal ?? 0) > 0 ? "default" : "warn"}
          footer="超限拒绝新登录"
        />
        <StatCard
          label="单账号上限"
          value={limitText(stats?.maxOnlinePerUser)}
          suffix={Number(stats?.maxOnlinePerUser ?? 0) > 0 ? "条" : undefined}
          icon={<Clock3 size={15} />}
          footer="超限顶掉最早会话 · 可在行内为个别账号单独指定"
        />
      </div>

      {stats && !stats.gatewayTracking && (
        <div className="mb-3 flex items-start gap-2 rounded-lg border border-warn/30 bg-warn-soft/40 px-3 py-2 text-[11.5px] text-ink-soft">
          <Badge tone="warn">兜底口径</Badge>
          <span>
            网关没有维护在线集合（未升级或 Redis 不可用），当前列表按「登录日志未结束 + 活跃键校验」
            推算，空闲超时的会话可能多显示一会儿；全局限额在此期间不生效。
          </span>
        </div>
      )}

      <section className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-[14px] border border-line bg-surface shadow-panel">
        <header className="flex shrink-0 flex-wrap items-center gap-2 border-b border-line px-3 py-2.5">
          <SearchInput
            value={keywordDraft}
            onChange={setKeywordDraft}
            onEnter={applyKeyword}
            onEscape={() => {
              setKeywordDraft("");
              setKeyword("");
              setPage(1);
            }}
            placeholder="搜索账号 / 昵称 / 登录 IP / 会话 ID"
            className="w-[280px]"
          />
          <Select
            value={clientType}
            onChange={(event) => {
              setClientType(event.target.value);
              setPage(1);
            }}
            className="h-8 w-[130px]"
            aria-label="客户端类型"
          >
            <option value="">全部客户端</option>
            {CLIENT_TYPE_OPTIONS.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </Select>
          <span className="ml-auto text-[11.5px] text-muted">
            {query.isFetching ? "刷新中…" : ""}
          </span>
        </header>

        <div className="min-h-0 flex-1 overflow-auto">
          <table className="w-full min-w-[860px] border-collapse text-left">
              <thead className="sticky top-0 z-10 bg-sunken">
                <tr className="border-b border-line text-[11px] text-muted">
                  <th className="px-3 py-2 font-medium">账号</th>
                  <th className="px-3 py-2 font-medium">客户端</th>
                  <th className="px-3 py-2 font-medium">登录 IP</th>
                  <th className="px-3 py-2 font-medium">登录时间</th>
                  <th className="px-3 py-2 font-medium">最后活跃</th>
                  <th className="px-3 py-2 font-medium">空闲剩余</th>
                  <th className="px-3 py-2 text-right font-medium">操作</th>
                </tr>
              </thead>
              <tbody>
                {query.isLoading || query.isError || rows.length === 0 ? (
                  <tr>
                    <td colSpan={7} className="border-b border-line px-3 py-2">
                      <div className="flex min-h-[240px] items-center justify-center">
                        {query.isLoading ? (
                          <Spinner label="在线会话加载中…" />
                        ) : query.isError ? (
                          <ErrorBlock
                            title="在线会话加载失败"
                            error={query.error instanceof Error ? query.error : new Error("查询失败")}
                            onRetry={() => void query.refetch()}
                          />
                        ) : (
                          <EmptyState
                            title="当前没有在线会话"
                            description={
                              keyword || clientType
                                ? "换个关键字或清空筛选再试。"
                                : "有人登录后这里会出现他的会话，页面每 10 秒自动刷新。"
                            }
                          />
                        )}
                      </div>
                    </td>
                  </tr>
                ) : rows.map((row) => {
                  const left = remaining(Number(row.expireMs), now);
                  return (
                    <tr
                      key={row.id}
                      onClick={() => setSelected(row)}
                      className={cn(
                        "cursor-pointer border-b border-line/70 text-[12px] last:border-b-0 hover:bg-row-hover",
                        selected?.id === row.id && "bg-accent-soft/40",
                      )}
                    >
                      <td className="whitespace-nowrap px-3 py-2">
                        <span className="flex flex-col leading-tight">
                          <span className="text-ink">{row.userName ?? "--"}</span>
                          <span className="text-[10.5px] text-muted">
                            {row.nickName ? `${row.nickName} · ` : ""}
                            {row.userId ? `#${shortId(row.userId)}` : "未知账号"}
                          </span>
                        </span>
                      </td>
                      <td className="whitespace-nowrap px-3 py-2 text-ink-soft">
                        {clientTypeLabel(row.clientType)}
                      </td>
                      <td className="whitespace-nowrap px-3 py-2 font-mono text-[11px] text-ink-soft">
                        {row.loginIp}
                      </td>
                      <td className="whitespace-nowrap px-3 py-2 text-ink-soft">
                        {formatMs(row.loginMs)}
                      </td>
                      <td className="whitespace-nowrap px-3 py-2 text-ink-soft">
                        {relative(Number(row.lastActiveMs), now)}
                      </td>
                      <td className="whitespace-nowrap px-3 py-2">
                        <Badge tone={left.tone}>{left.text}</Badge>
                      </td>
                      <td className="whitespace-nowrap px-3 py-2 text-right">
                        {canEditLimit && row.userId && (
                          <button
                            type="button"
                            aria-label={`设置「${row.userName ?? row.loginIp}」的会话上限`}
                            title="设置会话上限"
                            onClick={(event) => {
                              event.stopPropagation();
                              setLimitUser(row);
                            }}
                            className="inline-flex size-7 items-center justify-center rounded-md border border-transparent text-muted transition-colors hover:bg-sunken hover:text-ink"
                          >
                            <Settings2 size={14} />
                          </button>
                        )}
                        {canKick && (
                          <button
                            type="button"
                            aria-label={`强制「${row.userName ?? row.loginIp}」下线`}
                            title="强制下线"
                            onClick={(event) => {
                              event.stopPropagation();
                              void kick(row);
                            }}
                            className="inline-flex size-7 items-center justify-center rounded-md border border-transparent text-danger transition-colors hover:bg-danger-soft"
                          >
                            <LogOut size={14} />
                          </button>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
        </div>

        <footer className="flex shrink-0 items-center justify-between gap-2 border-t border-line px-3 py-2">
          <span className="text-[11px] text-muted">
            {autoRefresh ? `每 ${REFRESH_MS / 1000} 秒自动刷新` : "自动刷新已关闭"}
          </span>
          <Pagination page={page} size={PAGE_SIZE} total={total} onChange={setPage} />
        </footer>
      </section>

      <SessionDrawer
        row={selected}
        now={now}
        canReadOps={canReadOps}
        canKick={canKick}
        canEditLimit={canEditLimit}
        kicking={busy}
        onClose={() => setSelected(null)}
        onKick={(row) => void kick(row)}
        onKickUser={(row) => void kickUser(row)}
        onUserLimit={(row) => setLimitUser(row)}
      />

      <UserLimitModal
        row={limitUser}
        saving={busy}
        onClose={() => setLimitUser(null)}
        onSave={(userId, value) => void saveUserLimit(userId, value)}
      />

      <LimitModal
        open={limitOpen}
        stats={stats}
        saving={busy}
        onClose={() => setLimitOpen(false)}
        onSave={(totalValue, perUserValue) => void saveLimit(totalValue, perUserValue)}
      />
    </div>
  );
}
