import type { CrudColumn } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { UserRef, useUserName } from "@/components/ui/user-ref";
import { loadUserOptions } from "@/lib/queries";
import type { AdmLoginLogVo } from "@/lib/types";

function duration(row: AdmLoginLogVo): string {
  if (!row.logoutMs) return "进行中";
  const start = Number(row.loginMs);
  const end = Number(row.logoutMs);
  if (!Number.isFinite(start) || !Number.isFinite(end) || end <= 0) return "--";
  const seconds = Math.max(0, Math.round((end - start) / 1000));
  if (seconds < 60) return `${seconds} 秒`;
  const minutes = Math.floor(seconds / 60);
  return `${minutes} 分 ${seconds % 60} 秒`;
}

/** 结束原因：服务端写入的枚举值转中文；未知值原样显示，便于发现新增口径。 */
const LOGOUT_REASON_LABELS: Record<string, string> = {
  logout: "主动登出",
  replaced: "重复登录",
  timeout: "空闲超时",
  revoked: "强制下线",
  expired: "令牌过期",
  migration: "历史归并",
};

function logoutReason(row: AdmLoginLogVo): string {
  if (!row.logoutReason) return row.logoutMs ? "--" : "进行中";
  return LOGOUT_REASON_LABELS[row.logoutReason] ?? row.logoutReason;
}

export function LoginLogsPage() {
  const userName = useUserName();

  const columns: CrudColumn<AdmLoginLogVo>[] = [
    { key: "loginMs", label: "登录时间", type: "datetime" },
    {
      key: "userId",
      label: "用户",
      className: "whitespace-nowrap",
      render: (row) => <UserRef userId={row.userId} name={userName(row.userId)} />,
    },
    { key: "loginIp", label: "登录 IP", type: "code" },
    {
      key: "duration",
      label: "会话时长",
      sortable: false,
      className: "whitespace-nowrap",
      render: (row) => <span className="text-[11.5px]">{duration(row)}</span>,
    },
    { key: "logoutMs", label: "登出时间", type: "datetime" },
    {
      key: "logoutReason",
      label: "结束原因",
      sortable: false,
      className: "whitespace-nowrap",
      render: (row) => <span className="text-[11.5px]">{logoutReason(row)}</span>,
    },
    { key: "id", label: "日志编号", type: "id" },
  ];

  return (
    <CrudPage<AdmLoginLogVo>
      title="登录日志"
      subtitle="记录每次登录；「进行中」表示尚未登出，不代表当前在线。"
      prefix="/adm/login-log"
      columns={columns}
      fields={[]}
      itemLabel={(row) => row.id}
      defaultOrderBy="login_ms:desc"
      filters={[
        { type: "keyword", placeholder: "搜索登录 IP" },
        { type: "date-range", name: "login_ms", label: "登录时间", precision: "datetime" },
        { type: "entity", name: "user_id", label: "用户", loadOptions: loadUserOptions },
      ]}
      canCreate={false}
      canEdit={false}
      canDelete={false}
      emptyDescription="还没有登录记录。登录一次后这里会出现一条。"
      toForm={() => ({})}
      toPayload={() => ({})}
    />
  );
}
