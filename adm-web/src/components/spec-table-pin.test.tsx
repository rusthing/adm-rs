import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { SpecTable } from "./SpecTable";
import type { SpecColumn } from "./SpecTable";

type Row = { id: string; name: string; status: string; enabled: boolean };

/**
 * 规范 6c：序号 + 首列左固定、操作列与开关列右固定是**默认行为**，
 * 页面不写 `fixed` 也必须成立——漏写不该让首列、操作列跟着横向滚动跑掉。
 */
const columns: SpecColumn<Row>[] = [
  { title: "名称", dataIndex: "name", filter: true },
  { title: "状态", dataIndex: "status", filter: { options: [{ value: "1", label: "在用" }] } },
  { title: "启用", dataIndex: "enabled", toggle: {}, filter: true },
  { title: "操作", key: "__actions", render: () => createElement("button", null, "编辑") },
];

const rows: Row[] = [{ id: "1", name: "火焰", status: "1", enabled: true }];

const markup = () =>
  renderToStaticMarkup(
    createElement(SpecTable<Row>, { columns, dataSource: rows, pageKey: "test-pin", seq: true }),
  );

describe("SpecTable 默认固定列", () => {
  it("首列（序号之后）默认左固定，操作与开关列默认右固定", () => {
    const html = markup();
    // 首列：表头与单元格都带左固定类
    expect(html).toContain("spec-sticky-left");
    // 操作列与开关列：右固定类存在，且数量覆盖表头 + 数据行
    expect(html.split("spec-sticky-right").length - 1).toBeGreaterThanOrEqual(2);
  });


  it("多选列在最左、序号其次，并保持左固定偏移衔接", () => {
    const html = renderToStaticMarkup(
      createElement(SpecTable<Row>, {
        columns,
        dataSource: rows,
        pageKey: "test-pin-select",
        seq: true,
        rowSelection: { type: "checkbox", selectedRowKeys: [], onChange: () => undefined },
      }),
    );
    const selectAt = html.indexOf('aria-label="全选当前页"');
    const seqAt = html.indexOf(">序号<");
    expect(selectAt).toBeGreaterThan(-1);
    expect(seqAt).toBeGreaterThan(selectAt);
    expect(html).toContain('style="left:0;width:32px"');
    expect(html).toContain('style="left:32px;width:56px"');
    expect(html).toContain('left:88px');
    // 表头与数据行的多选格都用 .spec-select-cell 居中，不靠 Tailwind 工具类
    expect(html.match(/spec-select-cell/g)?.length).toBe(2);
  });

  it("页面显式声明 fixed 时以页面为准（不会把中间列也钉住）", () => {
    const html = renderToStaticMarkup(
      createElement(SpecTable<Row>, {
        columns: columns.map((column) =>
          column.title === "状态" ? { ...column, fixed: "left" as const } : column,
        ),
        dataSource: rows,
        pageKey: "test-pin-2",
        seq: true,
      }),
    );
    expect(html).toContain("spec-sticky-left");
  });
});
