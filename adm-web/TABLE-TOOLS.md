# 表格工具统一规范（Table Tools）

> 来源：老 adm-web `src/component/rebue/rebue-basis/rebue-table-basis/component/op-tools`（刷新 / 紧凑程度 / 列设置），
> 加上本轮补齐的列宽拖拽、表头升降序、表头左对齐与时间筛选精度。
> 新 adm-web 的表格全部由 `src/components/crud/CrudPage.tsx` 渲染，因此工具也收在 CrudPage 里统一渲染，页面不重复实现。

## 1. 长什么样

列表卡片工具栏最右侧固定一组图标按钮，顺序与含义固定：

| 顺序 | 工具 | 行为 |
|------|------|------|
| 1 | 刷新 | `invalidateQueries([prefix])`，重取当前表（树形表含排序用的全量列表），按钮在请求期间转圈并禁用 |
| 2 | 紧凑程度 | 面板里「默认 / 中等 / 紧凑」三选一，选中即生效并立刻记住，无保存按钮 |
| 3 | 列设置 | 展示列勾选、拖拽排序、重置 / 保存；有自定义设置时图标右上角带一个强调色小点 |
| 4 | 全屏 | 表格卡片撑满当前视口，`Esc` 或再点一次退出 |

样式约定：图标 14px、按钮 28×28、默认 `text-muted` + 透明描边，hover 出 `bg-sunken`，激活态 `bg-accent-soft` + 强调色文字；面板右对齐、圆角 12、`shadow-float`、`z-58`（在固定表头之上、Modal `z-60` 之下）。

## 2. 行为规范

- **只管理业务列**：排序列 / 序号列、状态开关列、操作列属于表格结构，始终显示，不出现在列设置里，也不参与拖拽排序。
- **至少保留一列**：「展示列」整体取消时保留当前第一列；最后一列的勾选框禁用。CrudPage 另有一层兜底，存储损坏也不会渲染出只有操作列的空表。
- **顺序即渲染顺序**：业务列保存的是 key 顺序，页面增删列后未知 key 自动忽略，新列按页面声明顺序补在末尾。排到第一位的业务列仍按表格既有规则左固定，横向滚动时保持身份列可见。
- **偏好只存本机**：键为 `adm.table.prefs.v1:<tableId>`，`tableId` 默认取页面 `prefix`；localStorage 被禁用（无痕 / 配额满）时降级为仅本次会话生效，不影响表格使用。
- **密度守恒**：紧凑程度只改单元格与表头内边距（`py-2.5/2` → `py-1.5` → `py-1`），字号、列宽、圆角不变。「重置」只恢复列（含列宽），不动已选密度。
- **列宽可调**：业务列右侧有 6px 的拖拽手柄，拖动实时改宽（72–720px），松手写入偏好；双击手柄或「重置」恢复内容自适应。列宽存 `TablePrefs.widths`，与其它偏好同键持久化。表格仍是 auto 布局，宽度是建议值，声明了 `truncate` 的列收缩效果最好；未声明截断的长内容仍会撑开列。
- **表头统一左对齐、排序图标靠右**：标题贴左、排序箭头贴列右缘（列宽手柄在更外侧）；`th` 不再跟随 `align="right"` / `type="number"` 右对齐，数字单元格仍右对齐并使用等宽数字（tabular-nums）。
- **表头吸顶**：表格用 `border-separate border-spacing-0`（`border-collapse` 会让 Safari 忽略 `th` 的 `sticky`），行线改画在单元格上；`th` 固定 `top-0`，纵向滚动始终可见，首列与右侧固定列各自保持横向上固定。
- **树形展开/收起归入工具条**：「全部展开 / 全部收起」两个图标与刷新/密度/列设置/全屏同尺寸（28×28），排在工具图标左侧；非树形表不渲染。
- **表头升降序**：点击列标题按「升序 → 降序 → 恢复默认」三态循环，当前排序列显示实心箭头，未激活列 hover 才显示淡箭头。排序状态进 queryKey，翻页保持；`_orderBy` 默认把列 key 转 snake_case，并把页面 `defaultOrderBy` 作为次级键。
  - 计算列（`urns`、`level`、`permCount`、`duration`、`configured` 等）必须声明 `sortable: false`，否则后端会静默忽略字段。
  - 树形表（`sortable.kind === "tree"`，组织 / 菜单 / 角色分组等）不开放表头排序：行序承载层级，按列重排会让子节点跑到父节点前面。
  - 数字型手动排序表（应用、角色、领域等）可以按列排序；排序激活期间自动隐藏「排序」列，避免序号与展示顺序互相矛盾。工具栏右侧显示「按「名称」升序 ×」的圆角提示，点掉即恢复默认并让排序列回来。
  - 字段名与 key 不一致时用 `sortKey` 覆盖，例如 `{ key: "updateMs", sortKey: "update_ms" }`。
- **全屏用固定层**：不调用浏览器 Fullscreen API（联邦 iframe 里需要宿主授权、且会盖掉宿主 UI）。卡片改为 `fixed inset-0 z-[55]`，Modal 仍在它之上。
- **刷新只重取数据**：不重置页码、关键字与筛选条件；写操作后的缓存失效仍走各页面原有的 `reload()`。

## 3. 代码位置

| 文件 | 职责 |
|------|------|
| `src/components/crud/table-tools.tsx` | 工具条与两个下拉面板（Portal、定位、外部点击 / Esc 关闭）、密度对应的 padding 常量 |
| `src/components/crud/table-prefs.ts` | 偏好的规范化、读写、列排序 / 隐藏 / 拖拽顺序 / 列宽的纯函数 |
| `src/components/crud/column-sort.ts` | 表头排序三态、camel → snake 字段转换、`_orderBy` 拼装 |
| `src/components/crud/table-prefs.test.ts` | 上述纯函数的单元测试 |
| `src/components/crud/CrudPage.tsx` | 读取并应用偏好、渲染 `TableTools`、全屏状态与 Esc 处理、把密度类拼进 `th` / `td` |

## 4. 页面怎么用

默认零配置：所有 `CrudPage` 自动带这套工具。

只有同一接口前缀下存在两张结构不同的表时，才需要显式区分偏好：

```tsx
<CrudPage prefix="/adm/user" tableId="adm/user-active" ... />
```

## 5. 与老 adm-web 的差异

- 老表格基于 antd，支持逐列「左固定 / 右固定」；新表格是自绘 `table` + `sticky`，首列固定、操作列与状态列右固定是布局结构。为避免自动列宽下多列固定互相挤压，**本次不提供逐列固定**，列设置保留显示 / 顺序 / 密度，列宽改由表头拖拽。
- 老表格列宽由 antd 内部维护；新表格把列宽并入 `TablePrefs`，与列设置共用一套 localStorage 键，清偏好时一起回到自适应。
- 老表格的「序号列」开关对应新表格的排序列；新表格的排序列承载拖拽与上移下移，隐藏后无法排序，因此不做开关。
## 6. 时间筛选精度

`date-range` 增加 `precision`，按业务字段选控件与边界：

```tsx
// 毫秒时间戳（日志、创建时间）：选到时分
{ type: "date-range", name: "login_ms", label: "登录时间", precision: "datetime" }

// 纯日期（生日、生效日）：选到天，缺省即此模式
{ type: "date-range", name: "birthday", label: "生日" }
```

- `date`：`type="date"`，开始取当天 00:00:00.000，结束取当天 23:59:59.999。
- `datetime`：`type="datetime-local"`，开始取所选时刻；结束未选秒时补到该分钟末（`:59.999`），选了秒则补到该秒末。两端仍按 `bt` / `ge` / `le` 下发毫秒值。
- 参数名带 `_ms` 的列一律用 `datetime`；用 `date` 会把「查 10:30 之后」放大成整天，日志类查询尤其明显。
