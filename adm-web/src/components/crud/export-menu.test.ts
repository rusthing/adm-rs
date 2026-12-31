import { describe, expect, it } from "vitest";
import { defaultExportScope, exportScopeOptions } from "./export-menu";

describe("ExportMenu 导出范围", () => {
  it("没有已选行时只导出当前筛选结果", () => {
    expect(exportScopeOptions(0)).toEqual([{ value: "filtered", label: "当前筛选结果" }]);
    expect(defaultExportScope(0)).toBe("filtered");
  });

  it("有已选行时菜单给出「已选 N 条」与「当前筛选结果」两个范围，默认导出已选", () => {
    expect(exportScopeOptions(3)).toEqual([
      { value: "selected", label: "已选 3 条" },
      { value: "filtered", label: "当前筛选结果" },
    ]);
    expect(defaultExportScope(3)).toBe("selected");
  });
});
