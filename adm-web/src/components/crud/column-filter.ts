/**
 * 列筛选（表头漏斗）的类型、参数拼装与文案。
 *
 * 与 `filters.ts` 的分工：
 * - `filters` 是页面在筛选行声明的业务条件（关键字、状态、时间范围……），跨列组合、长期存在；
 * - 列筛选是用户在表头按需开的一列一个条件，页面只声明「这一列可以筛」。
 *
 * 两者最后落到同一套 Bean Searcher 参数（`字段-op` / `字段-0…`），由 `search/page` 承载。
 * 后端解析不出数据库列的字段会被静默忽略，所以计算列（URN、权限数、登录时长）不要声明 `filter`。
 */

import type { PageQuery } from "@/lib/api-types";
import { formatRangeText, rangeValueToMs } from "@/lib/date-range";
import type { CrudCellType } from "./cells";
import { toSnakeCase } from "./column-sort";
import type { CrudDateRange, CrudFilterOption } from "./filters";

/**
 * 列筛选的声明。
 *
 * - 布尔简写 `filter: true`：字段名按 `sortKey` → key→snake_case 推断，控件与运算符按列类型推断；
 * - 对象形式：覆盖字段名、静态/异步枚举选项、时间精度与文本匹配方式。
 *
 * 同一字段不要在 `filters` 与列筛选里重复声明：参数同名，后合并的列筛选会覆盖筛选行的值。
 */
export interface CrudColumnFilter {
  /** 后端字段名，缺省 `sortKey` → key 转 snake_case。 */
  field?: string;
  /** 枚举列的静态选项；与 `loadOptions` 二选一，静态优先。 */
  options?: CrudFilterOption[];
  /** 枚举列的异步选项（应用、角色这类动态数据）。 */
  loadOptions?: () => Promise<CrudFilterOption[]>;
  /** 时间列的精度：`datetime` 选到分，缺省按列类型推断（`datetime` 列用分，其余按天）。 */
  precision?: "date" | "datetime";
  /** 文本列是否忽略大小写，缺省 `true`。 */
  ignoreCase?: boolean;
  /** 文本列改成等值匹配；`id` 类型列缺省即等值。 */
  exact?: boolean;
  /** 输入框占位文案，缺省「输入关键词」。 */
  placeholder?: string;
}

/** 一列筛选取值：文本/枚举/布尔是字符串，数值与时间是 `{ start, end }` 两端。 */
export type ColumnFilterValue = string | CrudDateRange;

/** 按列 key 索引的列筛选状态。 */
export type ColumnFilterValues = Record<string, ColumnFilterValue>;

export type ColumnFilterKind = "text" | "number" | "date" | "boolean" | "enum";

/** 解析后的列筛选：只保留拼参数与渲染控件需要的信息。 */
export interface ResolvedColumnFilter {
  kind: ColumnFilterKind;
  field: string;
  precision: "date" | "datetime";
  ignoreCase: boolean;
  exact: boolean;
  options?: CrudFilterOption[];
  loadOptions?: () => Promise<CrudFilterOption[]>;
  placeholder?: string;
}

/** `buildColumnFilterParams` / `hasActiveColumnFilters` 只需要列上的这几个字段，避免依赖整个 CrudColumn。 */
export interface ColumnFilterableColumn {
  key: string;
  label?: string;
  type?: CrudCellType;
  sortKey?: string;
  filter?: boolean | CrudColumnFilter;
}

/** 未声明的列返回 null；声明了才可能出现漏斗。 */
export function resolveColumnFilter(column: ColumnFilterableColumn): ResolvedColumnFilter | null {
  if (!column.filter) return null;
  const def = column.filter === true ? {} : column.filter;
  const type = column.type ?? "text";
  const enumLike = Boolean(def.options?.length || def.loadOptions);
  const kind: ColumnFilterKind = enumLike
    ? "enum"
    : type === "boolean"
      ? "boolean"
      : type === "number"
        ? "number"
        : type === "datetime" || type === "date"
          ? "date"
          : "text";
  return {
    kind,
    field: def.field ?? column.sortKey ?? toSnakeCase(column.key),
    precision: def.precision ?? (type === "datetime" ? "datetime" : "date"),
    ignoreCase: def.ignoreCase ?? true,
    exact: def.exact ?? type === "id",
    options: def.options,
    loadOptions: def.loadOptions,
    placeholder: def.placeholder,
  };
}

/** 单个取值是否生效；空白字符串与两端皆空的区间都不算。 */
export function isColumnFilterActive(value: ColumnFilterValue | undefined): value is ColumnFilterValue {
  if (value === undefined) return false;
  if (typeof value === "string") return value.trim() !== "";
  return Boolean(value.start || value.end);
}

/** 是否有任意列处于筛选状态；与筛选行共用「重置」与手动排序禁用逻辑。 */
export function hasActiveColumnFilters(
  columns: ColumnFilterableColumn[],
  values: ColumnFilterValues,
): boolean {
  return columns.some(
    (column) => resolveColumnFilter(column) !== null && isColumnFilterActive(values[column.key]),
  );
}

/** 当前激活的列筛选（按列声明顺序），用于筛选行上的条件标签。 */
export function activeColumnFilters(
  columns: ColumnFilterableColumn[],
  values: ColumnFilterValues,
): { key: string; label: string }[] {
  const result: { key: string; label: string }[] = [];
  for (const column of columns) {
    if (!resolveColumnFilter(column)) continue;
    const text = describeColumnFilter(column, values[column.key]);
    if (!text) continue;
    result.push({ key: column.key, label: `${column.label ?? column.key}${text}` });
  }
  return result;
}

function numberOrUndefined(raw: string | undefined): number | undefined {
  if (raw === undefined || raw.trim() === "") return undefined;
  const value = Number(raw);
  return Number.isFinite(value) ? value : undefined;
}

/**
 * 把列筛选序列化成 `search/page` 的参数。
 *
 * - 文本：默认 `ct` + `ic=true`，`exact` 时直接等值；
 * - 数值 / 时间：两端都有 → `bt`，只有一端降级为 `ge` / `le`（与筛选行的时间范围同口径）；
 * - 布尔 / 枚举：等值。
 *
 * 非法输入（数值列里写了非数字、时间范围只有非法值）整列跳过，不把必然失败的查询发出去。
 */
export function buildColumnFilterParams(
  columns: ColumnFilterableColumn[],
  values: ColumnFilterValues,
): PageQuery {
  const params: PageQuery = {};
  for (const column of columns) {
    const resolved = resolveColumnFilter(column);
    if (!resolved) continue;
    const value = values[column.key];
    if (!isColumnFilterActive(value)) continue;

    switch (resolved.kind) {
      case "enum":
      case "boolean": {
        if (typeof value === "string") params[resolved.field] = value;
        break;
      }
      case "text": {
        if (typeof value !== "string") break;
        if (resolved.exact) {
          params[resolved.field] = value;
          break;
        }
        params[`${resolved.field}-op`] = "ct";
        if (resolved.ignoreCase) params[`${resolved.field}-ic`] = "true";
        params[`${resolved.field}-0`] = value;
        break;
      }
      case "number": {
        if (typeof value === "string") break;
        const start = numberOrUndefined(value.start);
        const end = numberOrUndefined(value.end);
        if (start !== undefined && end !== undefined) {
          params[`${resolved.field}-op`] = "bt";
          params[`${resolved.field}-0`] = start;
          params[`${resolved.field}-1`] = end;
        } else if (start !== undefined) {
          params[`${resolved.field}-op`] = "ge";
          params[`${resolved.field}-0`] = start;
        } else if (end !== undefined) {
          params[`${resolved.field}-op`] = "le";
          params[`${resolved.field}-0`] = end;
        }
        break;
      }
      case "date": {
        if (typeof value === "string") break;
        const start = rangeValueToMs(value.start, resolved.precision, "start");
        const end = rangeValueToMs(value.end, resolved.precision, "end");
        if (start !== undefined && end !== undefined) {
          params[`${resolved.field}-op`] = "bt";
          params[`${resolved.field}-0`] = start;
          params[`${resolved.field}-1`] = end;
        } else if (start !== undefined) {
          params[`${resolved.field}-op`] = "ge";
          params[`${resolved.field}-0`] = start;
        } else if (end !== undefined) {
          params[`${resolved.field}-op`] = "le";
          params[`${resolved.field}-0`] = end;
        }
        break;
      }
    }
  }
  return params;
}

/** 条件标签里的一句话说明，例如「状态等于「启用」」「创建时间2026-12-01 ~ 2026-12-02」。 */
export function describeColumnFilter(
  column: ColumnFilterableColumn,
  value: ColumnFilterValue | undefined,
): string | null {
  const resolved = resolveColumnFilter(column);
  if (!resolved || !isColumnFilterActive(value)) return null;

  if (resolved.kind === "enum") {
    const text = typeof value === "string" ? value : "";
    const option = resolved.options?.find((item) => item.value === text);
    return `等于「${option?.label ?? text}」`;
  }
  if (resolved.kind === "boolean") {
    return `等于「${value === "true" ? "是" : "否"}」`;
  }
  if (resolved.kind === "text") {
    if (typeof value !== "string") return null;
    return `${resolved.exact ? "等于" : "包含"}「${value}」`;
  }
  if (resolved.kind === "number") {
    if (typeof value === "string") return null;
    const start = value.start?.trim();
    const end = value.end?.trim();
    if (start && end) return ` ${start} ~ ${end}`;
    if (start) return ` ≥ ${start}`;
    if (end) return ` ≤ ${end}`;
    return null;
  }
  if (typeof value === "string") return null;
  const text = formatRangeText(value, resolved.precision);
  return text ? ` ${text}` : null;
}
