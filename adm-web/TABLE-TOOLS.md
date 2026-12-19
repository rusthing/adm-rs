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
  - 层级固定：普通表头 `z-20`，固定列（排序 / 首列 / 开关 / 操作）表头 `z-40`，固定单元格 `z-15`。固定表头必须同时高于普通表头和固定单元格，否则纵向滚动时行内容会盖住列头，看起来像「有些列没有固定」。
  - 固定列宽度：排序列 `min-width` 112 / 150（树形），开关列 `min-width` 104，避免 auto 布局把它们挤窄后，固定列之间露出滚动内容。
  - **操作列正好放下操作**：操作列只声明 `width: 1` 并保持 `whitespace-nowrap`。auto 布局会把「多余宽度」按声明值/内容宽度分摊给各列，写死 160 时只剩一两个图标也要吃掉几百像素，还会把开关列挤出去；声明 1px 后该列收敛到内容的 min-content（图标 + 间距 + 内边距，一般 52–116px），剩余宽度全给业务列，按钮再多也不会溢出（列随内容长，行内不换行）。
  - 右固定列的 `right` 偏移取操作列实测宽度（`useLayoutEffect` + `ResizeObserver`），不能用上面的声明值；偏移量永远跟真实渲染宽度走，开关列不会被压在操作列下面。
  - 固定布局的表格（`table-fixed` + `<colgroup>`）走另一条路：列宽不会被摊分，但**没有声明宽度的操作列会被剩余空间均分**、声明过宽的又白占一大格。alarm / dcc / pong / ieh 的 `SpecTable` 与 msg 的 `SpecTable` 因此改成「离屏探针」——把表头与最多 12 行真实内容渲染到 `fixed; left:-99999px` 的容器里量一遍，取最宽值作为操作列宽度（`useLayoutEffect`，不带 0 值抖动）；用户拖过的宽度仍然优先。dbz 的表格是 auto 布局，操作列直接按 `width:1 / minWidth:1` + `whitespace-nowrap` 收敛。
  - 选择弹窗 `ManagedPicker` 与列表同一套：`border-separate` + 单元格 `sticky top-0` + 行线画在 `td` 上。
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
## 6. 时间范围筛选（统一组件）

所有「起止两端」的时间条件都走同一个组件 `src/components/ui/date-range-picker.tsx`，页面/各端不再各自摆两个原生 input。交互按 antd `RangePicker` 的人性化部分对齐：

- **收起态只占一个按钮**：日历图标 + 当前区间（如 `2026-12-01 08:00 ~ 2026-12-19 10:30`），未选时显示「全部时间」；有值时按钮高亮并带清除按钮。筛选行里不再出现「标签 + 两个输入框 + ~」这一长串。
- **展开后先给快捷档，再给起止输入**：快捷档分两组横排（每组一行 6 格），档位再多也不靠纵向滚动去翻：
  - 「相对现在」——半小时 / 1 / 2 / 3 / 6 / 12 小时，起点 = 点击那一刻往前推、终点 = 此刻；只在 `datetime` 精度出现（按天精度里「半小时前」和「今天」没区别，摆出来只是噪音）。
  - 「按自然日」——今天 / 昨天 / 近 7 天 / 近 30 天 / 本月 / 上月。
  - 业务自定义档（如轨迹的「前天」）排在第一组最前面，不要另起一套控件。
  - 鼠标悬停即在输入框里预览该区间，点击立即生效并收起，不需要再点「确定」。
- **起止可手填，结束旁有「现在」**：开始 / 结束互相约束（`min` / `max`），结束早于开始时提示「结束时间不能早于开始时间」并禁用「确定」；只填一端是合法用法（对应 `ge` / `le`）。「现在」把结束时间一步落到当前时刻（分钟精度，`nowValue()` 与相对档同口径），查最近一段时间不必手输分钟。
- **关闭方式**：Esc、点击面板外、页面滚动都会收起，焦点回到触发按钮；面板走 Portal（筛选行是横向滚动容器，原地展开会被裁掉），层级 `z-58`，在固定表头之上、Modal 之下。

`date-range` 的 `precision` 按业务字段选，缺省 `date`：

```tsx
// 毫秒时间戳（日志、创建时间）：选到分
{ type: "date-range", name: "login_ms", label: "登录时间", precision: "datetime" }

// 纯日期（生日、生效日）：选到天，缺省即此模式
{ type: "date-range", name: "birthday", label: "生日" }
```

- `date`：控件 `type="date"`，开始取当天 00:00:00.000，结束按当天 23:59:59.999 下发。
- `datetime`：控件 `type="datetime-local"`（分钟精度），开始取所选时刻；结束补到该分钟末（`:59.999`）。两端仍按 `bt` / `ge` / `le` 下发毫秒值。
- 预设的口径：`date` 精度的结束日包含当天；`datetime` 精度的相对区间（小时档 / 今天 / 近 N 天 / 本月）结束到「现在」，昨天 / 上月结束到 23:59，避免把未来时间查进来。
- 新增档位只改 `lib/date-range.ts` 的 `RANGE_HOUR_PRESETS` / `RANGE_PRESETS` 与 `PRESET_MINUTES`，面板按 `presetGroups(precision)` 自动分组；不要在各端页面里手写档位。
- 参数名带 `_ms` 的列一律用 `datetime`；用 `date` 会把「查 10:30 之后」放大成整天，日志类查询尤其明显。
- 纯逻辑（预设、格式化、校验）在 `src/lib/date-range.ts`，改动先补单测；老页面通过 antd 兼容层的 `DatePicker.RangePicker` 也会落到同一个组件，交互保持一致。

### 6.1 覆盖面（不能有漏）

| 前端 | 接入方式 |
|------|----------|
| adm / jobx / syn / oss / msg / alarm / dbz / dcc / pong / ieh | frontend-kit 受管：`ui/date-range-picker.tsx` + `lib/date-range.ts` 随 `kit sync` 同步，CrudPage 的 `date-range` 直接可用；老页面走各端 `compat.tsx` / `legacy-ui.tsx` 的 `DatePicker.RangePicker` |
| jobx / syn / pong / dtw 自绘页面 | 直接 import `DateRangePicker`，替换原有「两个 datetime-local + 应用按钮」；页面各自的毫秒 / 字符串语义在 `onChange` 里转换，组件只经手 `YYYY-MM-DD[THH:mm]` |
| smw（antd，contracts profile） | 不引入自绘组件，只给 antd `RangePicker` 传 `presets`（`src/lib/rangePresets.ts`），档位与自绘版一致（相对现在的半小时 / 1 / 2 / 3 / 6 / 12 小时 + 自然日六档） |
| uiam-web（不在 frontend-kit） | 手工移植一份 `src/components/DateRangePicker.tsx`（令牌换成 brand / ink-mute / surface-sunken），`src/lib/date-range.ts` 与母版保持逐字一致（直接 cp）；母版改交互语义时要同步这一份 |
| dtw 历史轨迹（实时地图浮窗） | 用统一组件（`datetime` 精度、`label="时间窗"`），把选中的区间折算回 `TrackRange.custom` 交给页面统一 `resolveTrackWindow`；轨迹特有的「不超过 30 天」等硬约束在 `onChange` 里拦下并就地提示，不发出必然失败的查询 |

各端自绘表格的操作列同样按上面第 2 节的规则收敛：`th` / `td` 写 `w-px` + `whitespace-nowrap`，宽度由内容决定；`table-fixed` 的表格（如 pong 的 SpecTable）与 antd 的固定列必须显式给宽度，取值以「按钮数 × 单按钮宽 + 间距 + 内边距」估，不随剩余空间摊宽。

复查方式（写死的 150/260px 往往在表头换行的写法里，单行 grep 会漏）：按「表头单元格的文字是操作」逐文件定位，再回看该 `<th>` 是否声明了 `w-[数字px]`；也可以先扫所有 `stickyRight` 且带 `w-[` 的表头，逐个确认它不是操作列。uiam 的三个网关分页（监听器 / 路由 / 负载均衡）在操作列左边还有一个右固定「状态」列，其 `right` 偏移改为实测（`src/lib/use-column-width.ts` 的 `useColumnWidth()` + `ResizeObserver`），不要再写死 120。

## 7. 列表交互统一规范（八条）

这八条是母版与所有接入 `frontend-kit` 的前端共同遵守的硬约定；`kit:check` 管的是文件一致性，行为一致性靠本节对照验收。

| # | 规则 | 母版实现 | 下游怎么落 |
|---|------|----------|-----------|
| 1 | 及时查询，不放「查询」按钮 | 关键字输入停顿 350ms 自动提交，回车立即提交；选择类条件改了就查 | CrudPage 内建；dtw/smw 各自 `SearchInput live` / `useLiveQuery` |
| 2 | 重置只留图标 + hint，紧跟条件之后 | `ResetFiltersButton`（回转箭头 14px、28×28、`title` + `aria-label`「重置关键字与筛选条件」），无可重置条件时不渲染 | 一律用 `ResetFiltersButton`，不要写「重置」文字按钮 |
| 3 | 布尔条件用下拉 | `def.type === "boolean"` 渲染 `<Select>`（全部 / 是 / 否） | 页面自建筛选同样用 Select，不用勾选框或双态按钮 |
| 4 | 总数只在列表左下角 | 分页区左侧「共 N 条」；树形表无分页时用 footer 兜底 | 工具条右上角、卡片标题、面板描述里的「共 N 条」一律删除；专做统计的看板/选择器不算 |
| 5 | 操作列的编辑 / 删除只留图标 + hint | `<button>` + SquarePen / Trash2，`title` 写「编辑「张三」」这种带对象的短句 | 图标用同族线性图标，hint 必须带对象名，别只写「编辑」 |
| 6 | 「更多」用点点点 | `row-actions-menu.tsx`：`MoreHorizontal` 15px，`aria-label="更多操作"` | 不写「更多」文字，也不用竖三点 |
| 7 | 「更多」菜单项用图标 + 文字 | 菜单项 `icon?: ComponentType`，渲染 14px 图标 + 文案 | 页面传 `icon`，不要只给文字 |
| 8 | 展开 / 收起只留图标 + hint | `TreeExpandControls`：全部展开 / 全部收起两个图标，`title` 说明作用范围 | 树表复用该组件，不写「全部展开」文字 |

补充约定：

- 总数与分页永远待在列表底部左侧；分页控件在右侧，中间留白。smw（antd）用 `.smw-pagination-bar { justify-content: flex-start }` 与 `.ant-table-pagination` 覆盖统一到左侧。
- 筛选行不放「刷新」：刷新统一由表格工具条（`TableTools` / `SmwTableTools` / dtw `TableToolGroup`）提供，同一行不重复摆语义相近的按钮。
- 规范里说的「图标」指已被用户认熟的惯用图标，不自造：重置 `RotateCcw`、编辑 `SquarePen`/`Pencil`、删除 `Trash2`、更多 `MoreHorizontal`、刷新 `RefreshCw`/`ReloadOutlined`、展开 `ChevronDown`、收起 `ChevronUp`。
- hint 同时写 `title` 与 `aria-label`，键盘与读屏用户拿到的信息与鼠标悬停一致。

## 8. 列筛选（表头漏斗）

能落到某一列上的条件，一律做成表头列筛选；筛选行只留「跨列关键字」这类没有单独列的条件。同一份口径只维护一处——之前在筛选行声明「启用 / 类型 / 时间 / 用户」，现在全部由列筛选承担。

两者落到同一套参数，不新增接口：列表本来就请求 `{prefix}/search/page`，后端按 Bean Searcher 规则解析 `字段-op` / `字段-N`，解析不出数据库列的字段静默忽略。

### 8.1 页面怎么开

列上声明 `filter` 即可：

```tsx
// 按列类型推断：文本→包含、数值/时间→范围、布尔→是/否、枚举→多选
{ key: "name", label: "名称", filter: true },

// 枚举列给静态选项（类型、主体这类固定枚举），面板即多选清单
{ key: "status", label: "状态", filter: { options: [{ value: "1", label: "启用" }] } },

// 动态选项：应用、用户这类从接口拉。页面已有一份数据时优先直接传 options，
// 条件标签才认得出名字；只有拿不到时才用 loadOptions。
{ key: "userId", label: "用户", filter: { options: userOptions } },

// 字段名与 key 对不上时覆盖（与排序共用 sortKey 的推断规则）
{ key: "updateMs", label: "更新时间", type: "datetime", sortKey: "update_ms", filter: true },
```

不声明就没有漏斗。计算列（`urns`、`permCount`、`duration`）不是数据库列，后端会静默忽略，**不要声明**。

### 8.2 运算符与控件（按列类型推断）

| 列 type / 声明 | 控件 | 参数 |
|---|---|---|
| text / code | 输入框 | `字段-op=ct&字段-ic=true&字段-0=值`；`filter: { exact: true }` 改为等值 `字段=值` |
| id | 输入框 | 等值 `字段=值`（ID 用包含会大面积误命中） |
| number | 起止两个数字框 | 两端 `bt`，单端 `ge` / `le`；非数字整列跳过 |
| datetime | 时间范围（统一组件，选到分） | `bt` / `ge` / `le`，毫秒下发，结束补到该分钟末 |
| date | 时间范围（选到天） | 同上，结束含当天 23:59:59.999 |
| boolean | 全部 / 是 / 否 | `字段=true` / `字段=false` |
| 声明了 options / loadOptions | 多选清单（超过 12 项带搜索框） | 一个值 `字段=值`；多个值 `字段-op=il&字段-0…N` |
| 任意列 + 面板顶部「为空 / 不为空」 | 三档：按值 / 为空 / 不为空 | 见下方口径表 |

同一字段多值即 IN，语义为「或」：`状态 ∈ {启用, 停用}` 是 `status-op=il&status-0=1&status-1=0`。

空值是一等条件，不带参数值：

| 列类型 | 为空 | 不为空 | 说明 |
|---|---|---|---|
| text / code / id / 字符枚举 | `字段-op=ey` | `字段-op=ny` | `IS NULL OR = ''` |
| number / datetime / date / boolean / 整数枚举 | `字段-op=nl` | `字段-op=nn` | 只判 `NULL` |

整数枚举（`link_type`、`client_type`、`person_type` 这类）必须显式写 `type: "number"`，否则空值口径会拿 `''` 去和整数比较，Postgres 直接报 22007 / 22P02。口径不匹配时也可以用 `filter: { emptyOp: "null" }` 单独覆盖。

`datetime` 精度只给日期（缺时间）时整列不发参数：`rangeValueToMs` 会拒绝没有时间部分的输入，避免把「查 10:30 之后」放大成整天。

### 8.3 交互与边界

- **入口**：表头右侧漏斗（12px），与排序箭头、列宽手柄同一行；常显低对比，有值时强调色 + 小圆点。表头右侧预留图标宽度，标题先截断、排序箭头再让位，漏斗本身不缩。
- **面板**：Portal、宽 272、`z-58`（在固定表头之上、Modal 之下）；Esc / 面板外 / 页面滚动都会收起并还焦点；文本与数字停顿 350ms 自动生效，其余控件改完即生效，不放「确定」。
- **三档模式**：顶部「按值 / 为空 / 不为空」。切到空值档不再渲染值控件，切回「按值」等于清除该列条件——空值不是一个特殊字符串，别在输入框里约定暗号。
- **枚举多选**：勾选即时生效，多项取「或」；点「清除」回到不限。仍然只是这一列的一个条件，不是多个条件。
- **进 queryKey**：改完自动重查并回第一页；「重置」与筛选行一起清掉。
- **条件标签**：筛选行里列出激活的列筛选（如 `名称包含「abc」`、`状态属于「启用、停用」`、`备注为空`），点掉即清除。列被列设置隐藏后表头入口消失，但标签还在，不会出现「有筛选却找不到在哪」。
- **必须计入 `hasActiveFilters`**：它同时控制重置按钮、树表自动展开和手动拖拽排序的开关。列筛选漏算时，用户筛出几行后拖拽，提交的是局部顺序，会把服务端全量顺序覆盖掉。
- **同一字段不要两处声明**：`filters` 与列筛选同名时参数会互相覆盖（合并顺序：筛选行 → 列筛选 → 分组栏，后者优先）。有列的字段就该只剩列筛选一处。
- **空值不落参数**：空白文本、空数组、两端皆空的区间都会从状态里删除，不产生 `字段-0=` 这类空条件。

### 8.4 代码位置

| 文件 | 职责 |
|------|------|
| `src/components/crud/column-filter.ts` | 取值联合类型、按列类型推断、参数拼装、激活判定、条件标签文案（纯函数） |
| `src/components/crud/column-filter.test.ts` | 上述纯函数的单测 |
| `src/components/crud/column-filter-panel.tsx` | 表头漏斗与面板（三档模式 + 文本 / 数字 / 时间 / 布尔 / 多选） |
| `src/components/crud/CrudPage.tsx` | 状态、表头入口、query 合并、重置与条件标签 |

### 8.5 下游怎么落

随 `frontend-kit` 同步：`column-filter.ts`、`column-filter.test.ts`、`column-filter-panel.tsx` 加入受管清单，`kit sync` 后 CrudPage 自动带上。dtw / smw / uiam 不在这份清单里，按 8.2 的参数口径自行在表头挂钩，语义必须一致（尤其 `ct` 的 `ic`、时间范围的毫秒边界、整数枚举的空值口径）。

### 8.6 adm 母版已开的列（照此铺开）

| 页面 | 已开列 |
|---|---|
| 用户管理 | 登录名、联系方式、实名、锁定、最近登录、创建时间、启用 |
| 人员档案 | 姓名、编码、手机、人员类型、启用 |
| 组织 | 组织、编码、类型、启用 |
| 菜单管理 | 菜单、编码、路径、类型、显示、启用 |
| 角色 | 角色、启用 |
| 权限 | 权限、主体、类型、启用 |
| 应用 | 应用、编码、端类型、类型、启用 |
| 权限分组 / 角色分组 | 分组、启用 |
| 领域、组织类型、人员类型、人员标签类型、编码类型 | 名称、编码、启用（编码类型页没有编码列） |
| 操作日志 | 操作时间、用户、类型、操作、访问路径、日志编号 |
| 登录日志 | 成功：登录时间、登出时间、登录 IP、日志编号；失败：尝试时间、登录账号、失败原因、登录 IP、日志编号 |
| 锁定日志 | 锁定时间、解锁时间、用户、日志编号 |

不铺的几类，下游照同一个判断走：

- **被左侧分组栏 `scope` 占用**（角色分组、权限分组、组织树这类）——scope 合并优先级最高，列筛选会被静默盖掉。
- **计算列 / 非数据库列**（URN 拼接、权限数、登录时长、实名核验徽标）——后端解析不出列名，筛了也不报错、只是无效。
- **还没有对应列的筛选字段**——人员档案的「编码类型」「创建时间」暂时留在筛选行，等补列再搬，不在两处并存。
