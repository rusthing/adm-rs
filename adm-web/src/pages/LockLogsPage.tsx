import { useMemo } from "react";
import type { CrudColumn } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import { UserRef, useUserName } from "@/components/ui/user-ref";
import { activeRecords } from "@/lib/active";
import { useUserOptions } from "@/lib/queries";
import type { AdmLockLogVo } from "@/lib/types";
import { History, Lock, LockOpen } from "lucide-react";

export function LockLogsPage() {
  const stats = useCrudStatCards({
    prefix: "/adm/lock-log",
    storageKey: "adm-lock-logs-stats",
    title: "锁定记录概览",
    unit: "条",
    cols: "sm:grid-cols-3",
    buckets: [
      {
        key: "all",
        label: "全部记录",
        query: {},
        icon: <History size={20} />,
        clickable: false,
        footer: "当前列表可见范围",
      },
      {
        key: "locked",
        label: "锁定中",
        query: { "unlock_ms-op": "nl" },
        icon: <Lock size={20} />,
        accent: "danger",
        footer: "点击只看尚未解锁的记录",
      },
      {
        key: "unlocked",
        label: "已解锁",
        query: { "unlock_ms-op": "nn" },
        icon: <LockOpen size={20} />,
        accent: "success",
        footer: "点击只看已经解锁的记录",
      },
    ],
  });
  const userName = useUserName();
  const usersQuery = useUserOptions();
  const userOptions = useMemo(
    () => activeRecords(usersQuery.data).map((item) => ({ value: item.id, label: item.name })),
    [usersQuery.data],
  );

  const columns: CrudColumn<AdmLockLogVo>[] = [
    { key: "lockMs", label: "锁定时间", type: "datetime", filter: true, className: "whitespace-nowrap" },
    {
      key: "userId",
      label: "用户",
      filter: { options: userOptions },
      className: "whitespace-nowrap",
      render: (row) => <UserRef userId={row.userId} name={userName(row.userId)} />,
    },
    {
      key: "lockReason",
      label: "锁定原因",
      filter: true,
      truncate: true,
      truncateClassName: "max-w-[260px] max-[1400px]:max-w-[150px]",
    },
    { key: "unlockMs", label: "解锁时间", type: "datetime", filter: true, className: "whitespace-nowrap" },
    {
      key: "unlockReason",
      label: "解锁原因",
      filter: true,
      truncate: true,
      truncateClassName: "max-w-[260px] max-[1400px]:max-w-[150px]",
    },
    { key: "id", label: "日志编号", type: "id", filter: true, className: "whitespace-nowrap" },
  ];

  return (
    <CrudPage<AdmLockLogVo>
      title="锁定日志"
      subtitle="登录失败导致账号锁定时会记录一条，解锁后显示解锁时间。"
      prefix="/adm/lock-log"
      exportEndpoint="/adm/lock-log/export"
      columns={columns}
      fields={[]}
      itemLabel={(row) => row.id}
      defaultOrderBy="lock_ms:desc"
      filters={[{ type: "keyword", placeholder: "搜索锁定 / 解锁原因" }]}
      canCreate={false}
      canEdit={false}
      canDelete={false}
      emptyDescription="还没有锁定记录。连续登录失败触发锁定后这里会出现一条。"
      toForm={() => ({})}
      toPayload={() => ({})}
      extraQuery={stats.extraQuery}
      statCards={stats.statCards}
      onStatFiltersChange={stats.onStatFiltersChange}
      onResetFilters={stats.onResetFilters}
      extraFilterActive={stats.extraFilterActive}
    />
  );
}
