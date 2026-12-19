import { useEffect, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import { createPortal } from "react-dom";
import { ListFilter, X } from "lucide-react";
import { cn } from "@/lib/utils";
import { overlayPortalTarget } from "@/components/ui/overlay";
import { DateRangePicker } from "@/components/ui/date-range-picker";
import { OptionButtons } from "@/components/ui/OptionButtons";
import { Button, Input, Select } from "@/components/ui/primitives";
import type { DateRangeValue } from "@/lib/date-range";
import { isColumnFilterActive, resolveColumnFilter } from "./column-filter";
import type { ColumnFilterableColumn, ColumnFilterValue, ResolvedColumnFilter } from "./column-filter";

/**
 * 表头列筛选的入口与面板。
 *
 * 交互（与表格工具、时间范围选择器保持同一语汇）：
 * - 漏斗图标常显但低对比，与未激活的排序箭头一致；有值时变强调色并带一个小圆点；
 * - 点开走 Portal（表头在横向滚动容器里，原地展开会被裁掉），层级 `z-58`：
 *   在固定表头之上、Modal 之下；Esc / 面板外 / 页面滚动都会收起；
 * - 文本与数值停顿 350ms 自动生效，其余控件改完即生效，不放「确定」按钮；
 * - 一列只有一个条件，清除即回到「不限」。
 */

type PanelPosition = Pick<CSSProperties, "left" | "top" | "bottom">;

const PANEL_WIDTH = 272;

/** 值变化后延迟提交；首次渲染不提交，避免打开面板就改一次查询。 */
function useDebouncedCommit<T>(value: T, commit: (value: T) => void, delay = 350) {
  const first = useRef(true);
  const commitRef = useRef(commit);
  commitRef.current = commit;
  useEffect(() => {
    if (first.current) {
      first.current = false;
      return;
    }
    const timer = window.setTimeout(() => commitRef.current(value), delay);
    return () => window.clearTimeout(timer);
  }, [value, delay]);
}

function PanelHint({ children }: { children: ReactNode }) {
  return <span className="text-[10.5px] leading-4 text-muted">{children}</span>;
}

function TextBody({
  resolved,
  label,
  value,
  onChange,
}: {
  resolved: ResolvedColumnFilter;
  label: string;
  value: ColumnFilterValue | undefined;
  onChange: (value: ColumnFilterValue) => void;
}) {
  const [text, setText] = useState(typeof value === "string" ? value : "");
  useDebouncedCommit(text, (next) => onChange(next));

  return (
    <div className="space-y-2">
      <Input
        autoFocus
        value={text}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter") onChange(text);
        }}
        onBlur={() => onChange(text)}
        placeholder={resolved.placeholder ?? (resolved.exact ? "输入完整值" : "输入关键词")}
        aria-label={`按「${label}」筛选`}
        className="h-8 text-[12.5px]"
      />
      <PanelHint>{resolved.exact ? "完全一致才命中。" : "包含即命中，忽略大小写。"}停顿 350ms 自动生效。</PanelHint>
    </div>
  );
}

function NumberBody({
  label,
  value,
  onChange,
}: {
  label: string;
  value: ColumnFilterValue | undefined;
  onChange: (value: ColumnFilterValue) => void;
}) {
  const range = typeof value === "object" && value !== null ? value : {};
  const [draft, setDraft] = useState({ start: range.start ?? "", end: range.end ?? "" });
  useDebouncedCommit(draft, (next) => onChange(next));

  return (
    <div className="space-y-2">
      <div className="grid grid-cols-2 gap-2">
        <Input
          autoFocus
          type="number"
          inputMode="decimal"
          value={draft.start}
          onChange={(event) => setDraft((current) => ({ ...current, start: event.target.value }))}
          placeholder="最小值"
          aria-label={`「${label}」最小值`}
          className="h-8 text-[12.5px]"
        />
        <Input
          type="number"
          inputMode="decimal"
          value={draft.end}
          onChange={(event) => setDraft((current) => ({ ...current, end: event.target.value }))}
          placeholder="最大值"
          aria-label={`「${label}」最大值`}
          className="h-8 text-[12.5px]"
        />
      </div>
      <PanelHint>两端都填按区间，只填一端按大于等于 / 小于等于；留空表示不限。</PanelHint>
    </div>
  );
}

function DateBody({
  resolved,
  label,
  value,
  onChange,
}: {
  resolved: ResolvedColumnFilter;
  label: string;
  value: ColumnFilterValue | undefined;
  onChange: (value: ColumnFilterValue) => void;
}) {
  const range: DateRangeValue = typeof value === "object" && value !== null ? value : {};
  return (
    <div className="space-y-2">
      <DateRangePicker
        value={range}
        onChange={(next) => onChange(next)}
        precision={resolved.precision}
        label={label}
        className="w-full"
      />
      <PanelHint>选完即生效；只选一端表示「该时刻之后 / 之前」。</PanelHint>
    </div>
  );
}

function BooleanBody({
  label,
  value,
  onChange,
}: {
  label: string;
  value: ColumnFilterValue | undefined;
  onChange: (value: ColumnFilterValue) => void;
}) {
  const current = typeof value === "string" ? value : "";
  return (
    <div className="space-y-2">
      <OptionButtons
        ariaLabel={`按「${label}」筛选`}
        options={[
          { value: "", label: "全部" },
          { value: "true", label: "是" },
          { value: "false", label: "否" },
        ]}
        value={current}
        onChange={(next) => onChange(next)}
      />
      <PanelHint>选「全部」等于清除该列条件。</PanelHint>
    </div>
  );
}

function EnumBody({
  resolved,
  label,
  value,
  onChange,
}: {
  resolved: ResolvedColumnFilter;
  label: string;
  value: ColumnFilterValue | undefined;
  onChange: (value: ColumnFilterValue) => void;
}) {
  const [loaded, setLoaded] = useState<{ options: { value: string; label: string }[]; error?: string; loading: boolean }>(
    { options: resolved.options ?? [], loading: false },
  );

  useEffect(() => {
    if (resolved.options?.length || !resolved.loadOptions) return;
    let cancelled = false;
    setLoaded({ options: [], loading: true });
    void resolved
      .loadOptions()
      .then((options) => {
        if (!cancelled) setLoaded({ options, loading: false });
      })
      .catch(() => {
        if (!cancelled) setLoaded({ options: [], loading: false, error: "选项加载失败，稍后重试" });
      });
    return () => {
      cancelled = true;
    };
  }, [resolved.options, resolved.loadOptions]);

  const current = typeof value === "string" ? value : "";
  return (
    <div className="space-y-2">
      <Select
        value={current}
        onChange={(event) => onChange(event.target.value)}
        aria-label={`按「${label}」筛选`}
        className="h-8 text-[12.5px]"
      >
        <option value="">{loaded.loading ? "加载中…" : "全部"}</option>
        {loaded.options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </Select>
      <PanelHint>{loaded.error ?? "选中即生效；停用项不在下拉里展示。"}</PanelHint>
    </div>
  );
}

/**
 * 表头右侧的漏斗按钮。`column.filter` 未声明时返回 `null`，页面不需要判断。
 */
export function ColumnFilterTrigger({
  column,
  value,
  onChange,
}: {
  column: ColumnFilterableColumn;
  value: ColumnFilterValue | undefined;
  onChange: (value: ColumnFilterValue | undefined) => void;
}) {
  const resolved = resolveColumnFilter(column);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [position, setPosition] = useState<PanelPosition | null>(null);
  const active = isColumnFilterActive(value);
  const label = column.label ?? column.key;

  const closeAndFocus = () => {
    setOpen(false);
    triggerRef.current?.focus({ preventScroll: true });
  };

  const openPanel = () => {
    const node = triggerRef.current;
    if (!node) return;
    const rect = node.getBoundingClientRect();
    const left = Math.max(8, Math.min(rect.left, window.innerWidth - PANEL_WIDTH - 8));
    const below = rect.bottom + 6;
    // 面板高度按 220 估：下方放不下且上方更宽裕就向上翻。
    const flip = below + 220 > window.innerHeight && rect.top > 260;
    setPosition(
      flip
        ? { left, bottom: Math.max(8, window.innerHeight - rect.top + 6) }
        : { left, top: below },
    );
    setOpen(true);
  };

  useEffect(() => {
    if (!open) return;
    const inside = (target: EventTarget | null) => {
      const node = target as Node | null;
      return Boolean(node && panelRef.current?.contains(node));
    };
    const onPointerDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (panelRef.current?.contains(target) || triggerRef.current?.contains(target)) return;
      setOpen(false);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      // 面板在弹窗里打开时，Esc 只关面板。
      event.stopPropagation();
      closeAndFocus();
    };
    const onDismiss = (event: Event) => {
      if (inside(event.target)) return;
      setOpen(false);
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("resize", onDismiss);
    window.addEventListener("scroll", onDismiss, true);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("resize", onDismiss);
      window.removeEventListener("scroll", onDismiss, true);
    };
  }, [open]);

  const commit = (next: ColumnFilterValue | undefined) => {
    onChange(next);
  };

  if (!resolved) return null;

  const title = active ? `「${label}」已有筛选，点击修改` : `按「${label}」筛选`;

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        aria-label={title}
        title={title}
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={() => (open ? closeAndFocus() : openPanel())}
        className={cn(
          "relative inline-flex size-[18px] shrink-0 items-center justify-center rounded border border-transparent text-muted/70 transition-colors",
          "hover:bg-sunken hover:text-ink",
          active && "bg-accent-soft text-accent-strong hover:bg-accent-soft hover:text-accent-strong",
          open && "text-ink",
        )}
      >
        <ListFilter size={12} />
        {active && (
          <span
            aria-hidden
            className="absolute -right-0.5 -top-0.5 size-1 rounded-full bg-accent ring-1 ring-surface"
          />
        )}
      </button>
      {open &&
        position &&
        createPortal(
          <div
            ref={panelRef}
            role="dialog"
            aria-label={`按「${label}」筛选`}
            tabIndex={-1}
            style={{ ...position, width: PANEL_WIDTH }}
            className="fixed z-[58] rounded-xl border border-line bg-surface p-2.5 shadow-float outline-none"
          >
            <div className="mb-2 flex items-center justify-between px-0.5">
              <span className="truncate text-[11.5px] font-medium text-ink-soft">按「{label}」筛选</span>
              <span className="text-[10.5px] text-muted">
                {resolved.kind === "text"
                  ? resolved.exact
                    ? "等于"
                    : "包含"
                  : resolved.kind === "number" || resolved.kind === "date"
                    ? "范围"
                    : "等于"}
              </span>
            </div>

            {resolved.kind === "text" && (
              <TextBody resolved={resolved} label={label} value={value} onChange={commit} />
            )}
            {resolved.kind === "number" && <NumberBody label={label} value={value} onChange={commit} />}
            {resolved.kind === "date" && (
              <DateBody resolved={resolved} label={label} value={value} onChange={commit} />
            )}
            {resolved.kind === "boolean" && <BooleanBody label={label} value={value} onChange={commit} />}
            {resolved.kind === "enum" && (
              <EnumBody resolved={resolved} label={label} value={value} onChange={commit} />
            )}

            {active && (
              <div className="mt-2 flex justify-end border-t border-line pt-2">
                <Button
                  size="xs"
                  variant="ghost"
                  icon={<X size={12} />}
                  onClick={() => {
                    onChange(undefined);
                    closeAndFocus();
                  }}
                >
                  清除
                </Button>
              </div>
            )}
          </div>,
          overlayPortalTarget(),
        )}
    </>
  );
}
