import { useMemo } from "react";
import type { CrudColumn } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { UserRef, useUserName } from "@/components/ui/user-ref";
import { opTypeApi } from "@/lib/api";
import { loadUserOptions, useOpTypeOptions } from "@/lib/queries";
import type { AdmOpLogVo } from "@/lib/types";

/** 操作类型筛选：与展示列共用同一份字典，避免下拉和表格出现两套文案。 */
async function loadOpTypeOptions() {
  const list = await opTypeApi.list({ _orderBy: "sort_order:asc" });
  return list.map((item) => ({ value: item.code, label: item.name }));
}

export function OpLogsPage() {
  const opTypesQuery = useOpTypeOptions();
  const userName = useUserName();

  const opTypeName = useMemo(() => {
    const map = new Map<string, string>();
    for (const item of opTypesQuery.data ?? []) map.set(item.code, item.name);
    return map;
  }, [opTypesQuery.data]);

  const columns: CrudColumn<AdmOpLogVo>[] = [
    { key: "createMs", label: "操作时间", type: "datetime", className: "whitespace-nowrap" },
    {
      key: "userId",
      label: "用户",
      className: "whitespace-nowrap",
      render: (row) => <UserRef userId={row.userId} name={userName(row.userId)} />,
    },
    {
      key: "opTypeCode",
      label: "类型",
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
      columns={columns}
      fields={[]}
      itemLabel={(row) => row.id}
      defaultOrderBy="create_ms:desc"
      filters={[
        { type: "keyword", placeholder: "搜索操作标题、访问路径或备注" },
        { type: "date-range", name: "create_ms", label: "操作时间", precision: "datetime" },
        { type: "entity", name: "op_type_code", label: "类型", loadOptions: loadOpTypeOptions },
        { type: "entity", name: "user_id", label: "用户", loadOptions: loadUserOptions },
      ]}
      canCreate={false}
      canEdit={false}
      canDelete={false}
      emptyDescription="还没有操作记录。完成一次新增 / 修改 / 删除后这里会出现一条。"
      toForm={() => ({})}
      toPayload={() => ({})}
    />
  );
}
