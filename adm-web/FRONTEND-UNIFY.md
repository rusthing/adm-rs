# 前端统一现状与收敛路线（2026-12-19，2026-12-22 复核）

> 范围：`rusthing` 下 13 个前端（adm / jobx / syn / oss / msg / alarm / dbz / dcc / pong / ieh / dtw / smw / uiam）。
> 判断标准只有一条：**同一个能力，全站只有一份实现**。同一件事有两份以上实现，就算未统一。

## 1. 各端档位实况（以 `frontend-kit.json` 为准）

13 端都已接入 kit，没有「不在 kit 内」的端了：dtw 的 20 处覆盖已全部回收（现在 0 覆盖，
只在 `dropFiles` 里丢 crud 骨架的 15 个文件，因为它的列表是树 + 地图页、不用 `CrudPage`）；
smw 已从 `contracts` 升到 `full`，antd 与 `@ant-design/icons` 已移除，UI 全部走 kit。

| 端 | profile | localOverrides | dropFiles | 含义 |
|---|---|---|---|---|
| adm / jobx / syn / oss / msg / alarm / dbz / dcc / pong / smw | full（默认） | 0 | 0 | 全量同步母版 UI |
| ieh | full | 1（`layout/nav.test.ts`） | 0 | 只剩导航图标相关测试差异 |
| dtw | full | 0 | 15（`components/crud/` 骨架与其测试） | 文件同步，列表走 `SpecTable` 直连、不用 `CrudPage` |
| uiam | components | 0 | 1 | 只同步共享元件；外壳/页面仍是本端遗产层，逐步迁移 |

> 下面 §1.1 / §1.2 保留 2026-12-19 当时「为什么没统一」的记录，作为收口过程的依据；
> 现状以上表为准。dtw 的第 2 步（换 `SpecTable`）与 smw 的第 6 步（去 antd）都已完成。

### 1.1 dtw：被 20 处覆盖 + 19 个丢弃挂住（历史：已收回）

覆盖清单（每条都有 reason/review 记录）：`auth/AuthContext.tsx`、`components/layout/{AppShell,nav,nav.test,use-shell-apps,CommandPalette}.tsx`、`components/ui/{OptionButtons,audit-password,overlay,primitives}.tsx`、`lib/{adm-api,auth-core,auth-storage,http,shell,utils}.ts`、`login/brands.tsx`、`pages/{ProfilePage,NotFoundPage}.tsx`、`scripts/export-page-components.mjs`。

丢弃清单：`src/components/crud/` 整包 19 个文件（CrudPage、cells、fields、filters、scope、sort、table-prefs、table-tools、tree-utils 及其测试）。

后果：dtw 的列表用的是自己 `ui/primitives.tsx` 里的 `Table` / `SortTh` / `TableWrap` / `TableToolGroup`，**手写 `<thead>`、`<tbody>`，粘性列偏移靠 `stickyLeftOffset` / `stickyRightOffset` / `actionWidth` 手算**。全端 16 处 `<Table>`，分布在 13 个页面。所以「换成 SpecTable」不是换一个 import，而是把每张表的 tbody 逐单元格 JSX 改写成 `columns[].render`——PersonsPage 一个 tbody 就 100+ 行。

### 1.2 smw：只同步契约，UI 是另一套技术栈（历史：已升 full）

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

字段名必须能被 `Column::from_str` 解析。**correction（2026-12-21 实测）**：此前这里写「写成
`eventCode` 会 parse 失败后静默跳过」，是错的。sea-orm 2.0.4 的派生
`sea-orm-macros-2.0.4/src/derives/column.rs::impl_col_from_str` 生成的匹配臂是

```rust
#column_str_snake | #column_str_mixed | #column_name => Ok(#ident::#column_iden)
```

即「snake_case ｜ lowerCamelCase ｜ 显式 `column_name`」三种写法都认，`eventCode` 能解析到
`EventCode` 列。真正会静默丢条件的只有两种：① 请求打到 `/page`（§5.1 第一段）；② 列名压根
不存在（拼错、或字段属于关联表）。

规范仍一律写 snake_case：与 SQL、后端 VO、日志、`ORDER BY` 对得上，拼错时评审更容易发现。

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
   `pageByGroup`、pong 目标的 `page-by-group`、ieh 运行记录的 `records`、adm 的
   `/adm/online-user/page`（在线会话来自缓存、不是数据库表，只有 `page/size` + 同名筛选
   字段），以及 dbz `control-panel`、uiam `api-catalog`、dtw `/region/list` 这类快照端点。
   挂上只会「显示条件但筛不动」，宁可先不挂；这些页面用工具条条件 + 本地过滤（数据量在
   几十条以内）承担检索。
3. 要覆盖第 2 类，需要后端把这些端点也切成 `SearchParams` 驱动的 `search/page`。
4. **单主体快照视图**（2026-12-20 补）：数据范围天然只有一个实例 / 一个定义版本 /
   一次试算，条数在几十条以内、且服务端不提供跨库检索端点。代表：smw `HistoryTrail`
   （`/smw/instance/{id}/history` 单实例轨迹）、`InstanceRuntimePanel`（`versionDetail`
   版本快照）、`DefinitionTrialPanel`（`trial` 内存试算结果）、`OpsPage` 的巡检四表
   （`/smw/inspection/page` 一次性扫描、每类硬上限 100）。前端本地过滤会让「翻页结果
   失真」，后端加 `search` 又没有检索基数，这类视图**不挂列筛选**；需要按条件缩小范围
   时，由上层的实例 / 定义 / 应用域筛选决定范围。

### 5.4 各端剩余项（2026-12-21 全量复核后重写）

先给结论：**13 端的业务列表已经全部落在 `search/page` 上并挂了表头列筛选**，下表只剩少数
「后端没有 search 变体」或「本来就该不挂」的位置。旧的待办条目（ieh 三页、syn 任务/幂等/错误
分析、pong 目标/运行记录、uiam 五个 tab、dbz 无 search/page 路由）已全部完成，不再是待办。

| 端 | 已完成（可核对端点） | 剩余 |
|---|---|---|
| adm / jobx / oss / dcc | `CrudPage` 内置 `searchPage` + 表头筛选 | jobx `GroupsPage`、oss `OverviewPage` 最近文件：无分页器快照，按 5.3-1 不挂 |
| alarm | 8 个列表全走 `search/page`（`#[router(crud)]` 自动生成），筛选键为列名 | 无 |
| dtw | 9 页全部 `searchPage`；`AlertsPage` 改为母版 `specColumnFilterParams` | 无 |
| smw | instance / mine / definition / task / inbox / audit / job / command / delegate / endpoint 均有 `search/page`（`smw-svr/src/web/ctrl/list_search.rs` 是唯一翻译点，audit 保留 `before_ms + before_id` 游标） | 巡检四表、单主体快照按 5.3-4 不挂 |
| ieh | 数据源 / 任务 / 文件 / 运行记录（`/ieh/run/search/page`）/ 行级错误（`/ieh/run-error/search/page`） | `/ieh/run/rows` 行明细只有物理分页，无 search 变体，按 5.3-4 不挂 |
| syn | 任务 `/syn/task/search/page`、幂等 `/syn/idem/search/page`、错误分析 `/syn/error-group/search/page`、`/syn/error-group/search/{id}/instance/page`、`/syn/error-instance/search/{id}/event/page`、源运行 `/syn/source-run/search/page` | 数据源 / 投递：前端用 `/list` 全量快照 + 无分页器，按 5.3-1 不挂 |
| dbz | kafka-broker / kafka-connect / sink-connector / source-connector（`#[router(crud)]`）+ dead-letter（显式 `search/page`） | `group/page` 与 control-panel 系列是手写端点，要挂筛选得先切 `SearchParams` |
| pong | 目标 `/pong/target/search/page-by-group`、运行记录 `/pong/probe-run/search/page`，两页都用 `specColumnFilterParams` | 分组树按 5.3-1/4 不挂；`/pong/target/runs` 单目标快照不挂 |
| uiam | 5 个 tab（监听器 / 路由 / 负载均衡 / 开放接口三张 / 发布历史）统一走 `lib/use-server-page.ts` → `search/page` | `api-catalog` 是全量清单、无分页器，按 5.3-1 不挂 |
| msg | `MessageTargetPage` 已挂；`EntityPage` **也已挂**（2026-12-21 复核纠错：`defaultColumnFilter` 按 `field.kind` 自动推断漏斗，`text→ct`、`bool→布尔`、`dic/select→枚举`、`u64→number`、`ms→datetime`，列定义处 `...(columnFilter ? { filter } : {})`，参数由 `specColumnFilterParams(columnsRef.current, …)` 随分页请求下发，`searchEndpoint` 默认即 true → `/{entity}/search/page`）。msg-svr 12 支 `#[router(crud)]` 自动生成 `search/page`，`delivery` / `delivery-target` / `delivery-channel` / `delivery-channel-log` / `dead-letter` 是显式 `search/page` | 无（此前的「FieldConfig 缺 filter」判断是扫描器只看字面量 `filter:` 造成的误报，`ref` 外键与 `categoryCode` 子树列按 5.3 不挂） |

### 5.5 参数类型

各端 `api/client.ts` 的 `QueryParams` 统一为 `PageQuery`（`[key]: QueryValue`，值可为数组），
否则枚举多选的 `字段-0/字段-1` 编译期就过不去；序列化统一走 kit `lib/http` 的 `toQueryString`。

## 9. 本轮全量复核与整改（2026-12-21）

做法：以 `frontend-kit.json` 的 `files` / `componentFiles` / `contractFiles` / `optionalFiles` /
`dropFiles` 算出每个端「不受管的自有文件」，再对这些文件跑规则正则（裸 `<table>`、
`window.confirm`、文字按钮「重置/更多/全部展开/全部收起」、原生 `datetime-local`、工具条
`共 N 条`、`type="checkbox"`、`/page` 端点、整数枚举缺 `type:"number"`），最后逐条人工核对
上下文排除误报。**只看函数名判断「筛选打到 `/page`」会误报**：必须解析
`export const XxxApi = { … }` 块拿到方法→URL 映射才能定论。

### 9.1 母版自身（adm-web）查出的问题

| 文件 | 问题 | 处理 |
|---|---|---|
| `src/components/ui/primitives.tsx` | `ResetFiltersButton` 渲染成「图标 + 文字『重置』」，与自身 JSDoc 重复两段都写「只留图标」、与 TABLE-TOOLS §7-2 冲突 | 改 28×28 图标按钮（`RotateCcw` `size-3.5`），label 默认「重置关键字与筛选条件」，删重复注释 |
| `src/pages/OrgUserRolesPage.tsx` | 组织 / 岗位 / 在岗人 / 更新时间四个实体列零列筛选 | 四列补 `filter`（orgsQuery `fullName ?? name`、`roleOptions()`、`name（shortId(id)）`、`updateMs` 加 `type:"datetime"`） |
| `src/components/ui/row-actions-menu.tsx` | 只在 `componentFiles`，`full` 档端拿不到，规则 6/7 要求「更多」用它 | 纳入 `files`（kit 1.1.8 → 1.1.10，受管文件 114 个） |
| `src/pages/PermissionsPage.tsx` | 删除按钮 `title` 与 `aria-label` 不一致 | 统一为「删除这条 URN」 |
| `src/components/ui/overlay.tsx` | `ConfirmOptions` 不支持「勾选才可确认」 | 新增 `requireCheck?: string`，状态随 options 变化复位，参与 disabled 与 run 早退 |

### 9.2 各端修正

- alarm `pages/categories`：文字「全部展开/全部收起」→ `TreeExpandControls`（`allExpanded` /
  `allCollapsed` 由 `expandableKeys` × `expandedKeys` 算），清 `ExpandOutlined/CompressOutlined`。
- dtw `pages/AlertsPage`：删手写 `enumFirst`（枚举多选只取 `values[0]`、空值档不发参数）与
  `buildAlertFilterParams` / `compactQuery`，改母版 `specColumnFilterParams(columns, columnFilters)`；
  `hasFilters` 改 `Object.keys(columnFilters).length > 0`（SpecTable 清空是 delete 键）；
  删重复实现 `lib/filters.ts` + `lib/filters.test.ts`。
- dtw `pages/RegionsPage`、`pages/RegionRulesPage`：文字展开控件 → `TreeExpandControls`，
  `expandableIds` 由 `allExpandableIds(baseTree)` memo 出来（Set）。
- pong `pages/groups`：同上换 `TreeExpandControls`；`pages/targets` 与 `TargetForm`：原生
  `datetime-local` → `DateTimeInput`（毫秒 `number | null`，`openSilence` 默认一小时后、
  `setSeconds(0,0)`），删 `dic/index.ts`、`lib/format.ts` 各一份 `datetimeLocalToMs` /
  `msToDatetimeLocal`。
- smw `pages/AuditPage`：`<Input type="datetime-local">` → `DateTimeInput precision="datetime"`，
  `QueryValues.before_ms` 改 `number | null`，去掉两处 `new Date().getTime()`。
- syn `features/tasks/verdict/DecisionTable`：手写两个文字展开按钮 → `TreeExpandControls dense`，
  `foldableIds` 取 `childIds.length > 0` 的行。
- alarm `src/api/{alert,event-category,event-log,event-policy,policy-silence,send}.ts`：删掉
  6 个仍指向 `/{crud}/page` 的 `page()` 方法（全端零调用，留着就是「按函数名选它 → 筛选
  静默失效」的陷阱）；详情抽屉用的 `listByAlert`（`/page` + `_size` + `_orderBy`）保留，
  它本来就不是列表检索。
- dbz `pages/kafka-connector`：工具条 `共 {n} 个连接器（含未纳管）` 去掉总数（SpecTable 底部左下
  已有「共 N 条」），只留说明。
- uiam `components/ConfirmDialog`：重写为母版 `KitConfirmDialog` 的**适配器**（对外保留
  `open/onCancel/onConfirm/requireCheck/busy`，内部映射 `options/onClose`、`busy → loading`），
  16 个调用点零改动；`apps/ProfileApp`：文字「全部收起/全部展开」→ `TreeExpandControls dense`。

### 9.3 判定为「不违规、不改」的项（附理由，避免下一轮重复报）

矩阵编辑器 / 专用表格：syn `AssertEditor`、`MappingEditor`、`RuleMatrix`、`DecisionTable` 矩阵区、
dtw `MapCalibrationModal`、uiam `ApiApp` 的 `table.tbl.catalog-schema`（抽屉内字段预览）。

扫描器口径提醒：判「有没有列筛选」不能只 grep 字面量 `filter:`——`msg EntityPage`、
uiam `Tabs` 这类由元数据推导列的页面，漏斗是 `defaultColumnFilter` / `column-filter.ts`
按 `kind` 算出来的，字面量扫描必然误报。
其余：`showTotal: total => 共 N 条` 与 SpecTable 默认文案同源不算重复；空态 `EmptyState` 里的
「重置」是空态引导动作；dbz `kafka-connector` 是集群全量快照不需要列筛选；msg `EntityPage`
缺 filter 能力是后端待办（见 5.4）；各端整数枚举列均已声明 `type:"number"`。
uiam `shell/Desktop.tsx` 两处 `window.confirm` 是**外壳同步守卫**（`discardChanges` 必须同步
返回布尔、`before-stop` 事件必须在同一 tick 里 `preventDefault`），换成 `useConfirm()` 会破坏
语义，保留；页面级删除/退出确认已统一走 `ConfirmDialog`。

### 9.4 kit 1.1.10 变更

1. `ResetFiltersButton` 图标化（母版 `primitives.tsx`）。
2. `src/components/ui/row-actions-menu.tsx` 升为受管文件，13 端同源。
3. `ConfirmOptions.requireCheck`（母版 `overlay.tsx`），uiam 的 `ConfirmDialog` 适配器靠它兜住
   「删库/强退」这类要勾选确认的动作。

### 9.5 kit 1.1.11：`useAsync` 占位值引用必须稳定（2026-12-21 晚追加）

线上实测 `alarm-web` 事件分类页直接白屏，控制台 `Minified React error #185`
（Maximum update depth exceeded）。根因不在该页的渲染逻辑，而在 `useAsync`：

```ts
const data = local ? local.value : (query.data ?? initial);   // initial 是调用点的内联字面量
```

调用点几乎都写成 `useAsync(fetcher, deps, [], key)`。`[]` 每次渲染都是新数组，
服务端数据到达前 `data` 的引用每帧都变；只要页面把 `data` 派生成 `useMemo` 再喂给
`useEffect` 里的 `setState`，就形成「渲染 → 新引用 → setState → 再渲染」自激。

修法（母版 `src/lib/useAsync.ts`，kit 1.1.11，13 端同步）：

- 占位值冻结在首次渲染那一份：`const initialRef = useRef(initial)`，`data` 用
  `query.data ?? initialRef.current`。占位本就没有「随渲染更新」的语义。
- 页面侧再加一道：派生数组驱动的 `setState` 要按键集比较，键集没变就返回原引用
  （`alarm-web/src/pages/categories/index.tsx` 已改）。

**判定口径**：`useAsync` 的 `initial` 一律当静态占位看待，不要传「会随时间变化」的值；
需要动态初值时应在拿到数据后由 `setData` 改写，而不是改 `initial`。

## 10. 2026-12-22：母版对《前端表格统一规范》的逐条回查

这一轮把 `doc/前端表格统一规范.md` 从头逐条对照母版实现，改的是「母版自己没照规范做」的地方，
改完经 kit 分发到 13 端。要点：

### 10.1 z-index 层级回到规范（§2）

`spec-table.css` 原来是 `.spec-sticky-left/right{z-index:2}`、`thead .spec-sticky-*{z-index:5}`，
`.spec-th{z-index:3}`——压不住行内单元格，横向滚动时行内容会盖住固定列表头。现在严格按 §2：
固定单元格 15 / 普通表头 20 / 固定列表头 40，`thead` 自身不设 `z-index`，`[data-compact-pins]` 同口径。

### 10.2 密度改用变量、默认值回到 8px（§8）

原实现用 Tailwind 的 `py-1 / py-0.5 / py-[1px]` 三档，实际是 4 / 2 / 2px，跟「默认 8 / 中等 6 / 紧凑 4」完全不符，
且默认密度取的是 `small`（最紧）。现在 `.spec-table-root{--spec-row-py:8px}`，`SpecTable` 按密度写
内联 `--spec-row-py`（8 / 6 / 4），`th` 与 `td` 共用同一个变量；`defaultTablePrefs()` 的默认密度改为 `default`。
行高不再写死（旧的 `th{height:36px}`、`td{height:34px}` 会把内边距吃掉），改由 padding 决定。

### 10.3 工具条顺序、面板与全屏（§3）

- 顺序改为 **刷新 → 密度 → 列设置 → 全屏**；排序胶囊与「共 N 条」进右角常驻块，量词统一为「共 N 条」。
- 密度下拉与列设置面板从 table 内部的绝对定位改成 `createPortal` 到 overlay 容器、`fixed z-[58]`、
  右对齐、贴边 8px、下方空间不足且上方更大时向上翻；滚动/缩放时按 `panelTick` 重算位置。
- 全屏 `z-[55] → z-[70]`，与面板、Toast 的层级不再打架。

### 10.4 刷新语义（§3）

`SpecTable` 新增 `refreshing`，刷新按钮在 `refreshing` 期间转圈并禁用；`onReload` 缺失时置灰不消失。
`CrudPage` 已经把 `refreshing || (query.isFetching && !query.isLoading)` 传进来，页面侧不用再各自实现。

### 10.5 列设置只列业务列、第一列锁定（§4）

`hideable:false` 的结构列（序号、操作）不再出现在列设置里；首业务列强制可见并在面板里禁用勾选框；
上下移按完整 key 序列换位但跳过结构列。结构列排序从一等公民降为「不可见、不可移」。

### 10.6 三态不换表（§4.4）

`LoginLogsPage` 原来按 `isLoading / isError / 空` 三个分支整表替换，表头与工具条会闪没；
改成常驻 `SpecTable`，`loading` 交组件、`locale.emptyText` 用 `EmptyState`、失败在表格上方给 `ErrorBlock`。
同一轮在 uiam `ReleasesTab`、pong `targets/runs` 也按这条收口。

### 10.7 死代码清理

- `ui/compat.tsx` 的 `Table`（第二套表格实现，`border-collapse: collapse` + `thead z-[1]`，全站零引用）已删。
- 11 个端的 `styles.css` 里 `.crud-table-scroll[data-compact-pins] … position: static` 是吸顶回退补丁，已删。

### 10.8 各端补齐的列表页缺陷

- dtw：`ControlPoints` / `PointFacilities` / `Occupancy` 三页接 `onReload`；`registry.ts` 补两条权限例外台账。
- pong：`targets` / `runs` 去掉与工具条重复的文字刷新按钮、去掉 `seq={false}`、去掉「共 N 个目标」自定义量词。
- ieh：`RunErrorPanel` 的 `run_id` 不再 `Number(...)`，u64 主键在浏览器里全程字符串。
- dbz：死信队列去掉「共 N 个问题组」。
- uiam：`Listeners` / `Balancers` / `Routes` / `Releases` / `OpenApi` 全部接 `onReload`，`Releases` 去掉整表替换。

## 11. 2026-12-25：弹出窗体点外不关闭（kit 1.1.40）

**新规范**（《前端架构与开发规范》§6.1）：Modal / Drawer / 确认框等弹出窗体（新建、编辑、详情、确认）点击遮罩或窗体外部一律不关闭；只能通过「取消 / 关闭」按钮、Esc 键或提交成功后的显式关闭退出。命令面板、下拉菜单、选择器弹层、通知中心等轻量浮层不在此列。

- 母版 `overlay.tsx` 的 `DialogFrame` 去掉遮罩 `onClick`，`OverlayProps` 移除 `dismissable`（Modal 与 Drawer 同口径；Esc 关闭保留）。
- `compat.tsx` 的 antd 兼容 `Modal` 不再把 `maskClosable` 传给 `KitModal`（属性仅兼容旧签名保留，不再生效）。
- 各端历史页面里残留的 `dismissable` / `maskClosable` 调用点全部清理；syn 自定义 `Drawer.tsx`（Drawer / Modal / ConfirmDialog）与 uiam 自定义 `ui.tsx`（Modal / Drawer）的遮罩 `onClick` 一并去掉。
- `spec-lint.mjs` 新增 `MODAL_OUTSIDE_CLOSE_PROP` 与 `MODAL_BACKDROP_CLICK` 两条门禁。
- kit 1.1.40 已同步 13 端；`kit check --all`、`spec:lint --all` 13 端 OK，13 端 typecheck/build 通过，已全端发布并 `WEB_VERIFY_OK`（详见 `doc/发布流程与踩坑备忘.md` §33）。
