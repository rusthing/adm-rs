import { describe, expect, it } from "vitest";
import { createElement } from "react";
import { listMetaForRows, rememberListResponse } from "./list-meta";
import { buildExportMatrix, exportCellText, exportRawText } from "./list-export";

describe("list-meta", () => {
  it("把列表请求 URL 贴到响应行上，展开行对象后仍可反查", () => {
    const page = { total: 12, pageNum: 1, list: [{ id: "1", name: "甲" }, { id: "2", name: "乙" }] };
    rememberListResponse(page, "/alarm/alarm/event-source/search/page?_page=2&_size=10&name-op=ct&name=x");
    const copied = page.list.map((row) => ({ ...row }));
    expect(listMetaForRows(copied)?.url).toContain("_page=2");
    // 元信息是不可序列化的 Symbol：提交接口时不会带出
    expect(JSON.stringify(copied[0])).toBe('{"id":"1","name":"甲"}');
  });

  it("空列表或非分页响应不产生导出元信息", () => {
    rememberListResponse({ total: 0, list: [] }, "/x/search/page");
    expect(listMetaForRows([])).toBeUndefined();
    rememberListResponse([{ id: "1" }], "/x/list");
    expect(listMetaForRows([{ id: "1" }])).toBeUndefined();
  });
});

describe("list-export 单元格", () => {
  it("优先提取 React 渲染文本，识别状态标签的 label", () => {
    expect(exportCellText(createElement("span", null, ["启用", " ", createElement("b", null, "A")]))).toBe("启用 A");
    expect(exportCellText({ label: "运行中" })).toBe("运行中");
    expect(exportCellText({ label: "运行中" }).length).toBe(3);
  });

  it("原始字段兜底处理空值/布尔/数组", () => {
    expect(exportRawText(null)).toBe("");
    expect(exportRawText(true)).toBe("是");
    expect(exportRawText(["a", 2])).toBe("a、2");
  });

  it("按列顺序构造行矩阵", () => {
    const columns = [
      { key: "name", label: "名称", read: (row: { name: string }) => row.name },
      { key: "id", label: "编号", read: (row: { id: string }) => row.id },
    ];
    expect(buildExportMatrix(columns, [{ id: "1", name: "甲" }])).toEqual([["甲", "1"]]);
  });
});
