import { useMemo } from "react";
import type { CrudColumn } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import { UserRef, useUserName } from "@/components/ui/user-ref";
import { activeRecords } from "@/lib/active";
import { useOpTypeOptions, useUserOptions } from "@/lib/queries";
import type { AdmOpLogVo } from "@/lib/types";
import { CalendarDays, CalendarRange, History } from "lucide-react";

function startOfTodayMs(): number {
  const now = new Date();
  now.setHours(0, 0, 0, 0);
  return now.getTime();
}

export function OpLogsPage() {
  const todayMs = startOfTodayMs();
  const weekAgoMs = todayMs - 6 * 24 * 60 * 60 * 1000;
  const stats = useCrudStatCards({
    prefix: "/adm/op-log",
    storageKey: "adm-op-logs-stats",
    title: "操作日志概览",
    unit: "条",
    cols: "sm:grid-cols-3",
    buckets: [
      {
        key: "all",
        label: "全部操作",
        query: {},
        icon: <History size={20} />,
        clickable: false,
        footer: "当前列表可见范围",
      },
      {
        key: "today",
        label: "今日操作",
        query: { "create_ms-op": "ge", "create_ms-0": todayMs },
        icon: <CalendarDays size={20} />,
        accent: "success",
        footer: "点击只看今天的操作记录",
      },
      {
        key: "week",
        label: "近 7 天",
        query: { "create_ms-op": "ge", "create_ms-0": weekAgoMs },
        icon: <CalendarRange size={20} />,
        accent: "warn",
        footer: "点击只看近 7 天的操作记录",
      },
    ],
  });
  const opTypesQuery = useOpTypeOptions();
  const usersQuery = useUserOptions();
  const userName = useUserName();

  const opTypeName = useMemo(() => {
    const map = new Map<string, string>();
    for (const item of opTypesQuery.data ?? []) map.set(item.code, item.name);
    return map;
  }, [opTypesQuery.data]);

  const opTypeOptions = useMemo(
    () => activeRecords(opTypesQuery.data).map((item) => ({ value: item.code, label: item.name })),
    [opTypesQuery.data],
  );
  const userOptions = useMemo(
    () => activeRecords(usersQuery.data).map((item) => ({ value: item.id, label: item.name })),
    [usersQuery.data],
  );

  const columns: CrudColumn<AdmOpLogVo>[] = [
    { key: "createMs", label: "操作时间", type: "datetime", filter: true, className: "whitespace-nowrap" },
    {
      key: "userId",
      label: "用户",
      filter: { options: userOptions },
      className: "whitespace-nowrap",
      render: (row) => <UserRef userId={row.userId} name={userName(row.userId)} />,
    },
    {
      key: "opTypeCode",
      label: "类型",
      filter: { options: opTypeOptions, dbValues: true },
      className: "whitespace-nowrap",
      render: (row) => {
        const name = opTypeName.get(row.opTypeCode);
        return <span title={`${name ?? row.opTypeCode}（${row.opTypeCode}）`}>{name ?? row.opTypeCode}</span>;
      },
    },
    {
      key: "opTitle",
      label: "操作",
      filter: true,
      truncate: true,
      truncateClassName: "max-w-[240px] max-[1400px]:max-w-[140px]",
    },
    {
      key: "opUrn",
      label: "访问路径",
      type: "code",
      filter: true,
      truncate: true,
      truncateClassName: "max-w-[240px] max-[1400px]:max-w-[140px]",
    },
    {
      key: "remark",
      label: "备注",
      filter: true,
      truncate: true,
      truncateClassName: "max-w-[240px] max-[1400px]:max-w-[140px]",
    },
    { key: "id", label: "日志编号", type: "id", filter: true, className: "whitespace-nowrap" },
  ];

  return (
    <CrudPage<AdmOpLogVo>
      title="操作日志"
      subtitle="记录谁在什么时间做了什么操作，仅供查看。"
      prefix="/adm/op-log"
      exportEndpoint="/adm/op-log/export"
      columns={columns}
      fields={[]}
      itemLabel={(row) => row.id}
      defaultOrderBy="create_ms:desc"
      filters={[{ type: "keyword", placeholder: "搜索操作标题、访问路径或备注" }]}
      canCreate={false}
      canEdit={false}
      canDelete={false}
      emptyDescription="还没有操作记录。完成一次新增 / 修改 / 删除后这里会出现一条。"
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
