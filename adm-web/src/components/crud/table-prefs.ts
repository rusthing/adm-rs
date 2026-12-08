/**
 * 表格工具的用户偏好：紧凑程度、隐藏列、列顺序。
 *
 * 规范（与 `table-tools.tsx` 的工具栏一起构成统一表格风格）：
 * - 只管理「业务列」。排序/序号列、状态开关列、操作列属于表格结构，始终显示，不参与隐藏与排序。
 * - 偏好按表格 id 存本机 localStorage；换浏览器 / 清缓存后回到默认，服务端不感知。
 * - 保存的是 key 而不是索引：页面增删列后，未知 key 自动忽略，新列按声明顺序补在末尾。
 */

export type TableDensity = "default" | "middle" | "compact";

export interface TablePrefs {
  density: TableDensity;
  /** 隐藏的业务列 key */
  hidden: string[];
  /** 业务列展示顺序；未出现在这里的列按声明顺序排在后面 */
  order: string[];
}

export const DEFAULT_TABLE_PREFS: TablePrefs = { density: "default", hidden: [], order: [] };

/** 存储键前缀；v1 便于以后改结构时不误读旧数据。 */
const STORAGE_PREFIX = "adm.table.prefs.v1:";

const DENSITIES: TableDensity[] = ["default", "middle", "compact"];

/** localStorage 在无痕模式 / 禁用 Cookie 时可能直接抛错，读写都要吞掉。 */
function storage(): Storage | null {
  try {
    if (typeof window === "undefined" || !window.localStorage) return null;
    return window.localStorage;
  } catch {
    return null;
  }
}

function uniqueKeys(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const keys: string[] = [];
  for (const item of value) {
    if (typeof item !== "string") continue;
    const key = item.trim();
    if (!key || seen.has(key)) continue;
    seen.add(key);
    keys.push(key);
  }
  return keys;
}

/** 把任意来源（本地存储、旧版本结构）的数据收敛成合法偏好。 */
export function normalizeTablePrefs(raw: unknown): TablePrefs {
  if (!raw || typeof raw !== "object") {
    return { density: "default", hidden: [], order: [] };
  }
  const record = raw as Record<string, unknown>;
  const density = DENSITIES.includes(record.density as TableDensity)
    ? (record.density as TableDensity)
    : "default";
  return {
    density,
    hidden: uniqueKeys(record.hidden),
    order: uniqueKeys(record.order),
  };
}

export function readTablePrefs(tableId: string): TablePrefs {
  const store = storage();
  if (!store) return { ...DEFAULT_TABLE_PREFS, hidden: [], order: [] };
  try {
    const raw = store.getItem(`${STORAGE_PREFIX}${tableId}`);
    return raw ? normalizeTablePrefs(JSON.parse(raw)) : { ...DEFAULT_TABLE_PREFS, hidden: [], order: [] };
  } catch {
    // 存储被禁用或内容损坏：按默认渲染，不影响表格可用性
    return { ...DEFAULT_TABLE_PREFS, hidden: [], order: [] };
  }
}

export function writeTablePrefs(tableId: string, prefs: TablePrefs): void {
  const store = storage();
  if (!store) return;
  try {
    store.setItem(`${STORAGE_PREFIX}${tableId}`, JSON.stringify(normalizeTablePrefs(prefs)));
  } catch {
    /* 配额满 / 无痕模式：偏好只在本次会话生效 */
  }
}

export function clearTablePrefs(tableId: string): void {
  const store = storage();
  if (!store) return;
  try {
    store.removeItem(`${STORAGE_PREFIX}${tableId}`);
  } catch {
    /* 同上，清不掉也不阻断重置 */
  }
}

/**
 * 按保存的顺序排列表；保存顺序里没有的列保持声明顺序追加在末尾。
 * 用 `Array.prototype.sort` 的稳定性保证同序并列时不打乱页面声明。
 */
export function orderColumns<T extends { key: string }>(columns: T[], order: string[]): T[] {
  if (order.length === 0) return columns;
  const rank = new Map(order.map((key, index) => [key, index]));
  const fallback = order.length;
  return [...columns].sort((a, b) => (rank.get(a.key) ?? fallback) - (rank.get(b.key) ?? fallback));
}

/** 列设置面板要展示的全量业务列（含隐藏项），按当前顺序。 */
export function columnRows<T extends { key: string }>(columns: T[], prefs: TablePrefs): T[] {
  return orderColumns(columns, prefs.order);
}

/** 实际渲染的业务列：先按顺序排，再剔除隐藏项。 */
export function applyColumnPrefs<T extends { key: string }>(columns: T[], prefs: TablePrefs): T[] {
  const hidden = new Set(prefs.hidden);
  return columnRows(columns, prefs).filter((column) => !hidden.has(column.key));
}

/** 勾选 / 取消勾选一列。 */
export function toggleHidden(hidden: string[], key: string, visible: boolean): string[] {
  if (visible) return hidden.filter((item) => item !== key);
  return hidden.includes(key) ? hidden : [...hidden, key];
}

/**
 * 把 `fromKey` 拖到 `toKey` 的位置，返回完整的业务列 key 顺序。
 * 两个 key 任一不在当前列里时原样返回当前顺序，避免脏数据把列弄丢。
 */
export function moveColumn<T extends { key: string }>(
  order: string[],
  columns: T[],
  fromKey: string,
  toKey: string,
): string[] {
  const keys = columnRows(columns, { ...DEFAULT_TABLE_PREFS, order }).map((column) => column.key);
  const from = keys.indexOf(fromKey);
  const to = keys.indexOf(toKey);
  if (from < 0 || to < 0 || from === to) return keys;
  const [moved] = keys.splice(from, 1);
  keys.splice(to, 0, moved);
  return keys;
}

/** 是否有任何非默认设置：用于在工具栏上给「列设置」加个提示点。 */
export function hasCustomPrefs(prefs: TablePrefs): boolean {
  return prefs.density !== "default" || prefs.hidden.length > 0 || prefs.order.length > 0;
}