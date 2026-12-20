import { useMemo } from "react";
import type { CrudColumn } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { UserRef, useUserName } from "@/components/ui/user-ref";
import { activeRecords } from "@/lib/active";
import { useUserOptions } from "@/lib/queries";
import type { AdmLockLogVo } from "@/lib/types";

export function LockLogsPage() {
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
    />
  );
}
