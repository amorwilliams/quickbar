# IPC 契约（跨端约定）

> 这份文档是 Rust ↔ Swift 的**唯一约定来源**。字段名、层级、JSON 形状只能在这里改；
> 单端 worker 不得私自增删字段。改动后由协调者通知两端。

## 通用约定
- 所有 IPC 用换行分隔的 JSON：`{ "method": "...", "params": {...} }` → `{ "ok": true, "result": ... }`
- 新字段一律**可选 + 有默认值**，旧端不应崩
- 布尔参数 Swift 传 camelCase（`confirmed`、`unattended`、`ai`），Rust 同时接受 snake_case 兼容

---

## chat 事件日志（v0.12）

聊天不再只有「消息」，而是**同一会话里的事件序列**。事件存储：`state.db` 的
`chat_messages` 表（列含 `kind`、`payload_json`，`ordinal` 递增）。

### 事件种类 `kind`
| kind | 说明 | `content` | `payload` |
|---|---|---|---|
| `message` | 用户/助手文本 | 正文 | — |
| `tool_call` | 用户点了聊天里的建议动作，开始执行 | 可为空 | 见下 |
| `tool_result` | 上面那次执行的结果 | 可放摘要 | 见下 |
| `error` | 可恢复错误（模型不可用、IPC 失败等） | 错误文案 | `{ code? }` |
| `meta` | 会话属性变更（模型/强度） | — | `{ model?, effort? }` |

`tool_call` / `tool_result` 的 `payload`：
```json
{ "toolId": "us-time-notify", "actionId": "notify-ny",
  "label": "美国时间通知 / 纽约时间",
  "ok": true, "summary": "纽约 (美东) …", "error": null, "durationMs": 18 }
```
- `tool_call`：`toolId`/`actionId`/`label` 必填，`ok`/`summary` 省略
- `tool_result`：`ok` 必填；成功带 `summary`，失败带 `error`

### `chat_show`（已存在，返回结构扩展）
```json
{ "id": "chat-…", "title": "…", "model": "pi:…", "effort": "low",
  "items": [ { "ordinal": 3, "kind": "tool_call", "role": null,
               "content": null, "payload": { … }, "createdAt": 1797… } ] }
```
- 旧客户端读 `messages` 的路径如需保留，Rust 可同时返回 `messages`（仅 `kind=message` 的子集）

### `chat_log_event`（新增）
参数：
```json
{ "id": "chat-…", "kind": "tool_call|tool_result|error|meta",
  "role": null, "content": null, "payload": { … } }
```
返回：`{ "id": "chat-…", "ordinal": 12 }`

规则：
- `kind` 只允许上表四种（`message` 走原有发送路径）
- 会话不存在返回错误（不隐式建会话）
- 事件与会话同生命周期（保留策略 20 会话一并级联删除）
- 搜索（`chat_search`）只索引 `kind=message` 的 `content`；`tool_result.summary` 站外可后续再纳入

---

## 确认 token（v0.11，已实现）
- `capability_invoke` 结果里 `confirmationToken` 在**顶层**与**内层 `result`** 各一份
- 自动化 run 只持久化内层 → 面板读 `capabilityCalls[].result.confirmationToken`
- 确认重试必须同时带 `confirmed: true` + `confirmationToken`；裸 `confirmed` 不再算批准
- 过期/已用/不匹配 → 返回明确错误文案，Swift 映射成中文提示

## 自动化运行待确认（v0.12，进行中）
- run 记录新增 `pendingConfirmations[]`：`{ capabilityId, argsHash, tokenId, confirmationToken, issuedAt, expiresAt }`
- 新 IPC：`automation_confirm_run { runId, capabilityId, confirmationToken }`
- 处理完所有 pending 才收尾 run；once 收尾后 `enabled=false`、`next_run_at` 清空

## 健康摘要（v0.12，进行中）
`health_summary {}` → 供「设置 → 维护 / 依赖」显示，全部只读：
```json
{ "daemon": { "pid": 1, "version": "0.12.0", "uptimeSecs": 12, "protocol": 2 },
  "db": { "path": "…/state.db", "schema": 3, "sizeBytes": 512000,
          "rows": { "automations": 1, "runs": 19, "chat_sessions": 3,
                    "chat_messages": 12, "audit_log": 64, "confirmation_tokens": 0 } },
  "automation": { "enabled": 1, "needsConfirmation": 0, "expiredPending": 0, "runningCount": 0, "lastRunAt": 1797… },
  "engines": { "splash": "running|stopped|unknown", "ollama": "running|stopped|unknown" },
  "problems": ["…"] }
```
- `problems` 是给用户看的短句数组（可为空），例如「有 2 条过期的待确认已被清理」
- 失败也要返回结构（`db` 部分可能为空），不要抛错

## 消息替换 / 重新生成（v0.12，进行中）
聊天 journal 是追加型；「重新生成」必须让旧回复在**重新加载后也不再显示**（否则会出现两条助手回复）。

### 存储
`chat_messages` 增加 `superseded_by_ordinal INTEGER NULL`（被哪条新消息取代）。
- 非空 = 该条不再展示（软隐藏，保留审计/事件完整性）
- 迁移：加法式，旧行为 NULL

### IPC
1. `chat_supersede_message { id, ordinal, supersededBy }` → `{ ok: true }`
   - `id` 会话 id；`ordinal` 被替换的消息；`supersededBy` 替换它的新消息 ordinal
   - 校验：会话存在、两条消息都存在、`supersededBy > ordinal`
2. `chat_show` 的 `items[]` / `messages[]` 默认**不返回** `superseded_by_ordinal` 非空的条目
   - 新增可选参数 `includeSuperseded: true` 时才返回，并在 item 上加 `supersededBy: <ordinal>`
3. `chat_search` 不返回被 supersede 的消息

## 性能采样（v0.12，进行中）
聚焦「打开到首帧」这类用户可感知延迟，采样只存聚合所需的最小数据。

### 存储
`perf_samples`：
- `id INTEGER PRIMARY KEY`
- `kind TEXT NOT NULL`（如 `panel_open`、`first_paint`、`daemon_ready`）
- `duration_ms INTEGER NOT NULL`
- `detail TEXT NULL`（如 tab 名，可空）
- `created_at INTEGER NOT NULL`
保留：每个 `kind` 最多 500 条（插入后裁剪）。

### IPC
1. `perf_record { kind, durationMs, detail? }` → `{ ok: true }`
   - `durationMs` 必须 > 0；`kind` 非空；否则明确错误
2. `perf_summary { kind?, sinceMs? }` → `{ ok: true, result: { items: [{ kind, count, p50, p95, max, lastAt }] } }`
   - 不带 `kind` 返回全部 kind
3. `health_summary` 增加 `perf: { panelOpenP50, panelOpenP95 }`（无样本时 null）

## 自动化运行取消与硬超时（v0.12）
- 新 IPC：`automation_cancel_run { runId }` → `{ ok: true }`
  - 兼容别名：`automation_cancel`、`cancel_automation_run`
  - 仅 `running` / `needs_confirmation` 可取消；`succeeded` / `failed` / `cancelled` 及其它状态返回中文错误
  - 取消后：若 agent 子进程仍在跑则终止；run 终态 `cancelled`，`error` 为「已取消」
  - 取消 `needs_confirmation` 时清空 `pendingConfirmations`，并作废已签发 confirmation token
  - 审计写一条 `automation.cancel`
- run 状态新增终态 `cancelled`
- prefs 键 `automation_timeout_secs`：默认 600，范围 30–3600，越界夹紧
  - 单次 run 超过上限 → 终止子进程，终态 `failed`，`error` 前缀「运行超时：」，且不自动重试
  - 审计写一条 `automation.timeout`
- daemon 启动时若 `automation_runs` 仍有 `running`，标记 `failed`，`error` 为「运行被中断（daemon 重启）」，并写审计
- `health_summary.automation` 增加 `runningCount`

