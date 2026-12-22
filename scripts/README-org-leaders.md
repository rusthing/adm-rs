# 组织主管（部门主管）批量导入

`adm_org_user_role` 是「组织 × 人 × 岗位」三元组，流程里的 `org_leader` 动态主体
就从这张表解析审批人。组织数量大（生产 125 个组织），逐个在 adm-web 里点太慢，
这里给一个 CSV 批量导入脚本。

## 为什么不在 adm-web 里做「批量导入」按钮

名单是一次性业务数据（各部门现任主管），不是日常运营动作；放进界面就要配套
做上传、预览、冲突处理、权限点和审计，长期价值低于维护成本。脚本 + CSV 更直接，
而且名单本身要业务方签字确认，天然是一次性交付物。

## CSV 格式

```csv
org_code,user_name,role_name
GXLH024,黄秋丽,部门主管
GXLH025,张三,部门主管
```

| 列 | 含义 | 说明 |
|---|---|---|
| `org_code` | `adm_org.code` | 部门编号，唯一 |
| `user_name` | `adm_user.name` | 用户名（`adm_user` 上唯一），不是手机号也不是昵称 |
| `role_name` | `adm_role.name` | 岗位名，只认角色分组「岗位」（含子分组）下的启用角色；默认 `部门主管`（迁移已确保存在，优先 id 6） |

表头必须有；`#` 开头的行当注释跳过。

## 用法

```bash
export DSN='postgres://admrs:<pwd>@192.168.50.16:5432/admrs'

# 1) 只体检，不写库（默认）
bash scripts/import-org-leaders.sh scripts/org-leaders.csv

# 2) 事务内试算：真跑一遍 INSERT 再回滚，确认真实影响行数
bash scripts/import-org-leaders.sh scripts/org-leaders.csv --verify

# 3) 正式写入
bash scripts/import-org-leaders.sh scripts/org-leaders.csv --apply

# 4) 组织已有主管、需要换人
bash scripts/import-org-leaders.sh scripts/org-leaders.csv --apply --replace
```

退出码：`0` 全部解析成功；`2` 有无法解析的行（组织/用户/岗位对不上）；`3` 有组织
已存在其他主管且没给 `--replace`。

## 体检会报什么

- **解析失败**：`org_code` / `user_name` / `role_name` 在 adm 里查不到（含已停用的组织、用户与角色；
  岗位还必须是角色分组「岗位」下的角色，权限角色不会被当成岗位）
- **多主管冲突**：同一组织已挂了别的 `部门主管` 行 —— 一个部门只能有一个现任主管，
  默认拒绝写入，避免出现「两个主管都收到审批」
- **同一组织在 CSV 里出现多次**：直接报错，名单本身有歧义

## 写入口径

- 只增不删：`--apply` 不会动其它岗位的三元组；`--replace` 只删同组织同岗位的旧行
- `id` 用 `max(id) + row_number()` 生成（没有序列，与迁移里的写法一致）
- 幂等：`on conflict (org_id, user_id, role_id) do nothing`，重复执行不报错

## 导入之后

1. smw 侧无需改配置：`org_leader` 解析器直接读 `adm_org_user_role`，下一次派单即生效；
2. 抽查：`select o.name, u.name, r.name from adm_org_user_role t join adm_org o on o.id=t.org_id join adm_user u on u.id=t.user_id join adm_role r on r.id=t.role_id join adm_role_group g on g.id=r.group_id where g.name='岗位' and r.name='部门主管' order by o.tree_code;`
3. 用一张真实请假单走一遍「组织内某人发起 → 主管审批」，确认审批人落到本部门主管而不是别人。
