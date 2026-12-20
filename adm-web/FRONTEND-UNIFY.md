# 前端统一现状与收敛路线（2026-12-19）

> 范围：`rusthing` 下 12 个前端（adm / jobx / syn / oss / msg / alarm / dbz / dcc / pong / ieh / dtw / smw），外加不在 kit 内的 uiam。
> 判断标准只有一条：**同一个能力，全站只有一份实现**。同一件事有两份以上实现，就算未统一。

## 1. 为什么 dtw-web、smw-web 没被统一

不是漏做，是 `frontend-kit.json` 里它们本来就是另一个档位。

| 端 | profile | localOverrides | dropFiles | 含义 |
|---|---|---|---|---|
| adm / jobx / syn / oss / msg / alarm / dbz / dcc / pong | full（默认） | 0 | 0 | 全量同步母版 UI |
| ieh | full | 2（`layout/nav.ts`、`nav.test.ts`） | 0 | 只剩导航图标差异 |
| **dtw** | full | **20** | **19** | 文件同步，但外壳/认证/HTTP/基础件/品牌全被本端覆盖，且整包丢弃 crud 骨架 |
| **smw** | **contracts** | 0 | 0 | 只同步契约（接口类型、HTTP 契约、依赖检查），UI 层自建 |

### 1.1 dtw：被 20 处覆盖 + 19 个丢弃挂住

覆盖清单（每条都有 reason/review 记录）：`auth/AuthContext.tsx`、`components/layout/{AppShell,nav,nav.test,use-shell-apps,CommandPalette}.tsx`、`components/ui/{OptionButtons,audit-password,overlay,primitives}.tsx`、`lib/{adm-api,auth-core,auth-storage,http,shell,utils}.ts`、`login/brands.tsx`、`pages/{ProfilePage,NotFoundPage}.tsx`、`scripts/export-page-components.mjs`。

丢弃清单：`src/components/crud/` 整包 19 个文件（CrudPage、cells、fields、filters、scope、sort、table-prefs、table-tools、tree-utils 及其测试）。

后果：dtw 的列表用的是自己 `ui/primitives.tsx` 里的 `Table` / `SortTh` / `TableWrap` / `TableToolGroup`，**手写 `<thead>`、`<tbody>`，粘性列偏移靠 `stickyLeftOffset` / `stickyRightOffset` / `actionWidth` 手算**。全端 16 处 `<Table>`，分布在 13 个页面。所以「换成 SpecTable」不是换一个 import，而是把每张表的 tbody 逐单元格 JSX 改写成 `columns[].render`——PersonsPage 一个 tbody 就 100+ 行。

### 1.2 smw：只同步契约，UI 是另一套技术栈

- 依赖栈不同：`antd@6` + `@ant-design/icons` + `ConfigProvider(zhCN)`；**没有 lucide-react、没有 @tanstack/react-query**。
- 列表用 antd `<Table>` + `Card`/`Space`/`Tag`，工具条是自建 `components/table/SmwTableTools.tsx` + `tablePrefs.ts` + `useSmwTablePrefs.tsx`，查询用自建 `components/query/useLiveQuery.ts`，表单用自建 `components/form/SchemaForm.tsx` + `lib/form-schema.ts`，外壳用自建 `layouts/AppLayout.tsx`，权限用自建 `auth/{PagePerm,PermButton,AuditPasswordInput}.tsx`。
- 体量：44 个页面（含 designer、examples），11 个页面渲染表格。
- 去 antd = 重做整个 UI 层 + 重写动态表单渲染器，是**产品级决定**，不是一次重构。

## 2. 全站未统一清单

### 2.1 表格（已收敛为一份母版，smw 除外）

| 实现 | 位置 | 现状 |
|---|---|---|
| `SpecTable`（唯一母版） | `adm-web/src/components/SpecTable.tsx` | adm（经 `CrudPage`）+ alarm/dbz/dcc/ieh/jobx/msg/oss/pong/syn/dtw 全部列表 |
| antd `Table` | smw-web 各页面 | **唯一未统一项**，待产品决定是否去 antd（第 4 步） |

已删除的重复实现：adm `crud/table-tools.tsx`、dtw `ui/table-tools.tsx` 与 primitives 里的 `Table`/`SortTh`/`Th`/`Td`/`TableWrap`、syn `components/table.tsx`、oss `components/data-table.tsx`、jobx 三页裸 `<table>` 与 `ui/table-tools.tsx`。

母版能力（各端只有一份）：表头三态排序、列宽拖拽与左右固定、密度、列设置（隐藏/顺序/保存为我的默认/恢复默认）、列筛选（空值、枚举多选、必填列不给空值）、行拖拽排序、树形展开、满高三段式布局、三态占位。

### 2.2 外壳、导航、命令面板

- kit `AppShell`：adm/jobx/syn/oss/msg/alarm/dbz/dcc/pong 已用；ieh 覆盖了 `nav.ts`。
- dtw：`AppShell`/`nav`/`use-shell-apps`/`CommandPalette` 四件套全本端覆盖（品牌雷达图标、地图满高画布、ephemeral 菜单策略）。
- smw：`layouts/AppLayout.tsx` 自建，与 kit 外壳无关。

### 2.3 认证与 HTTP

- kit：`auth/AuthContext.tsx`、`lib/auth-core.ts`、`lib/auth-storage.ts`、`lib/http.ts`、`lib/adm-api.ts`、`lib/crud-api.ts`。
- dtw：前五个全被本端覆盖（u64 无损序列化、`serviceBase`、`onUnauthorized`、accountAvatar 会话字段、`/adm` 归一化）。
- smw：自建 `auth/` + `api/`，走自己的请求封装。

### 2.4 表单 / 查询 / 时间范围

- kit：`crud/fields.tsx`、`crud/filters.ts`、`ui/date-range-picker.tsx`、`lib/date-range.ts`。
- smw：自建 `form/SchemaForm.tsx` + `lib/form-schema.ts` + `query/useLiveQuery.ts`。
- dtw：`ui/FormModal.tsx`、`ui/EntityPicker.tsx` 自建（学校式 CRUD 表单没走 kit）。

### 2.5 样式与依赖

- 各端各自一份 `src/styles.css` 或 `src/styles/global.css`（token 相同，文件不同；`src/styles.css` 在 kit 里是保护文件）。
- 自 `SpecTable` 起，表格骨架样式改为组件自带 `src/styles/spec-table.css`，这是唯一一个"样式跟着组件走"的先例，后续同类骨架都按这个办。
- 依赖：只有 smw 多一套 antd；其余端栈一致（react 19 + lucide + react-query + tailwind）。

## 3. 收敛路线（按风险与收益排序）

**完成记录（2026-12-19）**：第 0～3 步全部落地并发布。adm `f5af671`，alarm `182d593`、dbz `c5700dd`、dcc `fb2f33f`、ieh `655fbb9`、jobx `6aa42b2`、msg `8fb4374`、oss `0e5ca5c`、pong `4224831`、syn `377b69c`、dtw `164d545`；11 个站点 `WEB_VERIFY_OK`，线上产物均含母版新文案。剩余：第 4 步 smw（需拍板去 antd）、第 5 步覆盖回收。

**第 0 步（已完成，2026-12-19）**：母版 `SpecTable` 与 `crud/column-filter.ts` 不再依赖 `crud/cells`（`ColumnFilterType` 移入 column-filter，cells 反向引用）；`dtw` 的 dropFiles 放开 `column-sort*`、`filters*` 四个纯函数文件。现在 dtw 已经能直接编译母版表格，`kit check` 全绿。

**第 1 步｜工具条与表格收敛第一波（无 WIP 冲突）**
syn（6 处 TableShell）、oss（3 处）、jobx（3 页裸 table）→ `SpecTable`；完成后删除 `syn-web/src/components/table.tsx`、`oss-web/src/components/data-table.tsx`、jobx 三个页面的裸 table 与自建工具条。
验收：`tsc --noEmit`、`vitest run`、`vite build`，`--web-only` 暂存 + `--deploy-web` 发布，三节点 `index.md5` 一致、路由 200。

**第 2 步｜dtw 表格统一（16 张表逐页）**
每页把 tbody 改成 `columns[].render`，删除该页的 `TableToolGroup`（改用 SpecTable 内建工具条）、`TableWrap`、手算 sticky 偏移；页面的搜索/查询区保留在表格上方。
13 页迁完后：删 `ui/primitives.tsx` 里的 `Table`/`SortTh`/`Th`/`Td` 与 `ui/table-tools.tsx`，并把 `primitives.tsx` 覆盖从 kit manifest 移除。
注意：dtw 当前有未提交改动（`ControlPointsPage`、`LocatorsPage`、`PointFacilitiesPage`、`RegionAlarmTypesPage` 及 date-range 四件），这 4 页需等提交后再动，其余 9 页可先做。

**第 3 步｜adm 母版自身收口（已完成，2026-12-19 `f5af671`）**
`CrudPage` 的表格渲染层改为 `SpecTable`，删掉自建 thead / 分页 / `table-tools` / 列宽测量 / 全屏层；`table-prefs` 退化为 localStorage 适配层，密度词汇统一为母版 `small/middle/default`（旧 `compact` 读入迁移）。母版补齐「列顺序」与「结构列不可隐藏」，`crud/table-states.test.ts` 作为骨架契约纳入 kit 受管文件（dtw 因丢弃 CrudPage 而排除）。adm 测试 227 条全绿。

**第 4 步｜smw（最大的一步，需产品决定）**
- 4a 架构统一：外壳换 kit `AppShell`、认证换 kit `AuthContext`、HTTP 换 kit `lib/http`，antd 暂时只留在表单控件里。
- 4b 组件统一：antd `<Table>` → `SpecTable`，`SmwTableTools`/`tablePrefs`/`useSmwTablePrefs` 删除。
- 4c 清理：移除 antd 与 `@ant-design/icons`，`SchemaForm` 改走 kit `crud/fields.tsx`。

**第 5 步｜覆盖回收（已完成，2026-12-19）**
dtw 20 处、ieh 2 处 `localOverrides` 全部清零，回归「超集 + app.config 声明端差异」：
- 能力回填母版：`lib/u64`（RawU64 无损序列化）、`lib/http`（`serviceBase`/`createClient`/`onUnauthorized`/数组 query/body restoreU64）、`lib/adm-api`（`AdmApiError`/`authApi`）、`AuthContext`（`sessionExpired`/`authzBuiltin`/`onUnauthorized`）、`lib/color`、`lib/utils`（`dash`/`subtreeIds`/`formatDuration`/`startOfDayMs`/`endOfDayMs`/`rangeStartMs`/`rangeEndMs`）、`QueryValue` 支持嵌套数组、`primitives` 全面 `forwardRef` + `TagPill`/`Tone`/`SearchInput`/`Spinner.className`/`ErrorBlock.title`/`Hint.tone|className`/`Switch.ariaLabel|size`/`Badge.pulse|mono|color`、`overlay` 的 `size|bodyClassName|backdrop` 与统一 `ConfirmDialog`（Provider 与页面自持共用一份实现）、`nav` 的定位图标族 + `shouldKeepEphemeralMenus` + `configureMenuPathResolver` 扩展点、`OptionButtons` 的 `icon`/`title`/`readOnly` 与逐项键盘导航。
- 端差异改由 `app.config` 表达：`brandIcon`、`profileLabel`、`crossShellPalette`、`profileHints`。
- 端领域代码下沉：dtw 的 `RegionTagRef`/`parseRegionTag`/`splitRegionTags`/`joinRegionTags` 移到 `dtw-web/src/lib/region-tag.ts`，`region-tree` 与实时地图统一走它。
- 顺带收口：`syn` 的 `app.config.ts` 不再手写结构类型；`dtw` 的 `types.ts` 不再自带 `QueryValue/PageQuery`。
- ieh 的 `run/run-error` 路径别名改由 `app-navigation.ts` 注册 `configureMenuPathResolver(menuNavigationPath)`。

**第 6 步｜smw 彻底统一（进行中）**
去 antd：外壳/认证/HTTP 换 kit，`<Table>` → `SpecTable`，`SchemaForm` 走 `crud/fields.tsx`，最终移除 `antd` 与 `@ant-design/icons`。

## 4. 验收口径（每一步都按这个走）

1. `tsc --noEmit` 无错误；`vitest run` 全绿；`vite build` 成功。
2. `node scripts/frontend-kit.mjs check --app <x>` 通过，母版与新端文件 md5 一致。
3. 发布走 `./deploy-all.sh --web-only <app>` → `--deploy-web --stage <dir> <app>`，三节点 `index.md5` 一致、`gz/br/zst` 齐全、路由 200。
4. 涉及表格交互的页面（排序 / 列筛选 / 列宽 / 行选择 / 展开）必须浏览器实测后再算完成。

## 5. 列筛选与服务端检索口径（2026-12-20）

**一句话**：列表分页一律打 `search/page`，参数一律是实体列名（snake_case）加运算符；`/page` 只留给详情与老调用方。

### 5.1 为什么必须走 search/page

框架有两条分页端点，能力不同：

| 端点 | 参数绑定 | 认什么 |
|------|----------|--------|
| `GET /{crud}/page` | `Query<XxxQueryDto>` | 每个条件一字段的等值 + `_keyword`；**没有运算符概念** |
| `GET /{crud}/search/page` | 扁平 `HashMap` → `SearchParams` | `字段=值`、`字段-op=ct/bt/il/nl…`、`字段-0/1…`、`字段-ic`、`_keyword` |

列筛选发出的正是后者（`specColumnFilterParams` → `字段-op` / `字段-0…`）。打在 `/page` 上会被
静默丢弃：**漏斗显示了、`total` 也没变**，看起来像「筛选没生效」。这是本轮之前 most 端列表
「筛不动」的根因。

字段名必须能被 `Column::from_str` 解析，即实体列名 `event_code`；写成 `eventCode` 会被
`parse` 失败后静默跳过（同样不报错）。

### 5.2 各端落地情况

| 端 | 状态 |
|----|------|
| adm / jobx / oss / msg | `CrudPage` 内置 `searchPage`，声明式列表天然合规 |
| dtw | 9 页服务端分页均已 `searchPage` |
| uiam | 监听器 / 路由 / 负载均衡 / 发布历史 / 开放接口 5 处已改 |
| dbz | 上游 / 下游 / 集群 / 连接器 4 页改 `search/page` 并补列筛选 |
| alarm | 8 个列表全量改 `search/page`；筛选行驼峰键改列名（`event_code` / `alert_status` / `notify_state` / `event_source_id` / `alert_level_group_id` / `last_trigger_ms` / `send_ms` / `trigger_ms`） |
| dcc | 数据源、运行记录改 `search/page` 并补列筛选 |

### 5.3 不挂漏斗的判定（都写进了代码注释）

1. **没有分页器的全量快照**：看板卡片、树视图、抽屉内部预览表（`pagination={false}`）。
2. **自定义聚合端点**：分页参数由业务自定、不解析字段运算符，例如 dcc 检查项的
   `pageByGroup`、pong 目标的 `page-by-group`、ieh 运行记录的 `records`。挂上只会
   「显示条件但筛不动」，宁可先不挂。
3. 要覆盖第 2 类，需要后端把这些端点也切成 `SearchParams` 驱动的 `search/page`。
4. **单主体快照视图**（2026-12-20 补）：数据范围天然只有一个实例 / 一个定义版本 /
   一次试算，条数在几十条以内、且服务端不提供跨库检索端点。代表：smw `HistoryTrail`
   （`/smw/instance/{id}/history` 单实例轨迹）、`InstanceRuntimePanel`（`versionDetail`
   版本快照）、`DefinitionTrialPanel`（`trial` 内存试算结果）、`OpsPage` 的巡检四表
   （`/smw/inspection/page` 一次性扫描、每类硬上限 100）。前端本地过滤会让「翻页结果
   失真」，后端加 `search` 又没有检索基数，这类视图**不挂列筛选**；需要按条件缩小范围
   时，由上层的实例 / 定义 / 应用域筛选决定范围。

### 5.4 待办（按端列清）

- ieh：数据源 / 任务 / 文件（`/page` → `search/page` + 列筛选，任务是 `group_code`）。
  运行记录页与行级错误面板**已完成**（2026-12-20）：分别走 `/ieh/run/search/page`、
  `/ieh/run-error/search/page`，方向/状态/时间范围三个筛选控件下线改由表头承担；
  行明细 `/ieh/run/rows` 只有物理分页、没有 search 变体，按 5.3 第 4 条不挂。
- jobx `GroupsPage`、oss `OverviewPage` 的「最近文件」：无分页器的全量快照，确认不挂。
- msg：`MessageTargetPage` **已完成**（2026-12-20，`message_id` / `target_category_id` 数值、
  `target_id` / `match_labels` 文本）。`EntityPage` 是「一个页面渲染 17 张表」，列由
  `FieldConfig` 生成、字段上没有 filter 声明，所以即使打开 `searchEndpoint` 也只换端点、
  不出漏斗；要挂需先给 `FieldConfig` 加 `filter` 能力并在列生成处透传（同时把
  `searchable` 的顶部等宽筛选行下线）。msg-svr 侧 `delivery` / `delivery-target` /
  `delivery-channel` / `delivery-channel-log` / `dead-letter` 五支已有 `search/page`，
  其余实体还要后端补。
- dbz：**dbz-svr 目前没有任何 `search/page` 路由**（`dead-letter` 的 `/page`、`/group/page`
  与 `control-panel` 全是手写端点），要挂列筛选得先把这几支切成 `SearchParams` 驱动；
  `kafka-broker` / `kafka-connect` / `sink-connector` 已是 search/page，不受影响。
- syn：错误分析（`/syn/error-group/page`、`/syn/error-group/{id}/instance/page`、
  `/syn/error-instance/{id}/event/page`）是聚合端点，需按 `SearchParams` 重写后挂；
  任务 / 幂等已在上文完成。
- pong：目标 / 运行记录 / 分组（聚合端点优先）。
- syn：任务 / 幂等 / 错误分析 —— 后端是手写 SeaORM `svc.page`，要挂列筛选得先加
  `search/page`；`TasksPage` 目前还固定 `pageNum: 1`，缺分页器。
- uiam：`api-catalog` 与 5 个 tab 的自定义端点。
- smw：**已全量铺开**（2026-12-20）。`smw-runtime` 新增 `ListSearch`（`Condition` +
  `sorts` + `page/size`），`smw-svr/src/web/ctrl/list_search.rs` 是唯一翻译点
  （`SearchParams::from_query` + `build_search_condition`）；instance / instance/mine /
  definition / task / inbox / audit / job / command / delegate / endpoint 均已有
  `search/page`，audit 保留 `before_ms + before_id` 游标语义。巡检四表与单主体快照
  按 5.3 第 4 条不挂。

### 5.5 参数类型

各端 `api/client.ts` 的 `QueryParams` 统一为 `PageQuery`（`[key]: QueryValue`，值可为数组），
否则枚举多选的 `字段-0/字段-1` 编译期就过不去；序列化统一走 kit `lib/http` 的 `toQueryString`。
