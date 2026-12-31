import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { SpecTable } from "./SpecTable";
import { rememberListResponse } from "@/lib/list-meta";

describe("SpecTable 统一导出范围", () => {
  it("显式多选把已选行交给工具条唯一的导出菜单，选中条里不再出现「导出所选」", () => {
    const rows = [{ id: "1", name: "A" }];
    rememberListResponse({ list: rows, total: 1 }, "/demo/page?_page=1&_size=10");
    const html = renderToStaticMarkup(createElement(SpecTable<{ id: string; name: string }>, {
      pageKey: "export-scope-test",
      rowKey: "id",
      dataSource: rows,
      columns: [{ title: "名称", dataIndex: "name" }],
      pagination: { current: 1, pageSize: 10, total: 1 },
      rowSelection: { type: "checkbox", selectedRowKeys: ["1"], onChange: () => undefined },
      selectedRows: rows,
    }));
    expect(html).toContain("导出（可选已选 1 条或当前筛选结果）");
    expect(html).not.toContain("导出所选");
  });
});
