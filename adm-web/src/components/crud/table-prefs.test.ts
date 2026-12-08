import { describe, expect, it } from "vitest";
import {
  DEFAULT_TABLE_PREFS,
  applyColumnPrefs,
  columnRows,
  hasCustomPrefs,
  moveColumn,
  normalizeTablePrefs,
  orderColumns,
  readTablePrefs,
  toggleHidden,
  type TablePrefs,
} from "./table-prefs";

const COLUMNS = [
  { key: "code", label: "编码" },
  { key: "name", label: "名称" },
  { key: "remark", label: "备注" },
];

const prefs = (patch: Partial<TablePrefs> = {}): TablePrefs => ({
  ...DEFAULT_TABLE_PREFS,
  hidden: [],
  order: [],
  ...patch,
});

describe("normalizeTablePrefs", () => {
  it("缺省与非法密度回落到 default", () => {
    expect(normalizeTablePrefs(null)).toEqual({ density: "default", hidden: [], order: [] });
    expect(normalizeTablePrefs({ density: "huge" }).density).toBe("default");
    expect(normalizeTablePrefs({ density: "compact" }).density).toBe("compact");
  });

  it("数组去重、去空、只收字符串", () => {
    expect(
      normalizeTablePrefs({ hidden: ["name", "name", "", 3, " remark "], order: ["code"] }),
    ).toEqual({ density: "default", hidden: ["name", "remark"], order: ["code"] });
  });

  it("结构损坏的字段按空数组处理", () => {
    expect(normalizeTablePrefs({ hidden: "name", order: {} })).toEqual({
      density: "default",
      hidden: [],
      order: [],
    });
  });
});

describe("orderColumns / columnRows", () => {
  it("按保存顺序排，未登记的列保持声明顺序追加", () => {
    const ordered = orderColumns(COLUMNS, ["remark", "code"]);
    expect(ordered.map((column) => column.key)).toEqual(["remark", "code", "name"]);
  });

  it("空顺序不动原数组", () => {
    expect(orderColumns(COLUMNS, [])).toBe(COLUMNS);
    expect(columnRows(COLUMNS, prefs()).map((column) => column.key)).toEqual(["code", "name", "remark"]);
  });

  it("隐藏列从渲染序列里剔除，但列设置里仍能看到", () => {
    const current = prefs({ hidden: ["name"] });
    expect(applyColumnPrefs(COLUMNS, current).map((column) => column.key)).toEqual(["code", "remark"]);
    expect(columnRows(COLUMNS, current).map((column) => column.key)).toEqual(["code", "name", "remark"]);
  });
});

describe("toggleHidden", () => {
  it("勾选与取消勾选都不产生重复项", () => {
    expect(toggleHidden([], "name", false)).toEqual(["name"]);
    expect(toggleHidden(["name"], "name", false)).toEqual(["name"]);
    expect(toggleHidden(["name"], "name", true)).toEqual([]);
    expect(toggleHidden([], "name", true)).toEqual([]);
  });
});

describe("moveColumn", () => {
  it("往下拖插到目标位置", () => {
    expect(moveColumn([], COLUMNS, "code", "remark")).toEqual(["name", "remark", "code"]);
  });

  it("往上拖插到目标位置", () => {
    expect(moveColumn([], COLUMNS, "remark", "code")).toEqual(["remark", "code", "name"]);
  });

  it("保留已有顺序，不把未参与拖拽的列丢掉", () => {
    const order = ["remark", "name", "code"];
    expect(moveColumn(order, COLUMNS, "code", "remark")).toEqual(["code", "remark", "name"]);
  });

  it("未知 key 原样返回当前顺序", () => {
    expect(moveColumn(["remark"], COLUMNS, "ghost", "code")).toEqual(["remark", "code", "name"]);
  });
});

describe("hasCustomPrefs / readTablePrefs", () => {
  it("默认设置之外才算自定义", () => {
    expect(hasCustomPrefs(prefs())).toBe(false);
    expect(hasCustomPrefs(prefs({ density: "compact" }))).toBe(true);
    expect(hasCustomPrefs(prefs({ hidden: ["name"] }))).toBe(true);
  });

  it("无 localStorage（测试 / 无痕禁用）时安全返回默认值", () => {
    expect(readTablePrefs("adm/user")).toEqual({ density: "default", hidden: [], order: [] });
  });
});