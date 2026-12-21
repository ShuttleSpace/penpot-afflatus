# ChangeSet 安全原型与证据（P0-04）

- 状态：已验证（8 项测试全部通过，含真实 Penpot 场景）
- 实现：`prototypes/penpot-changeset/changeset.py`
- 测试：`prototypes/penpot-changeset/test_changeset.py`
- 测试日志：`prototypes/penpot-changeset/evidence/tests.log`（`Ran 8 tests ... OK`）
- 真实执行账本：`prototypes/penpot-changeset/evidence/real-ledger.json`
- 环境：本地自托管 Penpot 2.18.7 + 官方 MCP 插件桥，测试文件 `DIW Phase0 Probe`（临时页 `P0-04 changeset probe`，测试后删除）。

## 安全机制

1. **审批绑定**：`Approval` 同时绑定 `changeset_id`、`content_hash=sha256(canonical(operations))`、`base_snapshot_hash`、`approver`。变更任何操作内容后 `content_hash` 失配 → `approval_invalid`，不发送任何操作。
2. **快照防陈旧**：执行前重新读取真实文件快照（revn + 全页形状树 + engine pluginData），与审批 base hash 比较；不一致 → `stale_snapshot`，零写入。
3. **逐操作前置条件 & 人工编辑冲突**：更新/删除操作在写入前重新读取目标指纹；目标缺失、非 `engine_managed` 用户节点、或被人工修改（与 base 指纹不同）→ `conflict`，拒绝覆盖。创建/更新形状带 `engine_managed="true"`、`engine_op_id`、`engine_changeset_id` 标记。
4. **幂等与重复操作**：操作以 `(changeset_id, op_id)` 为键，账本记录 `request_hash=sha256(operation)` 与结果；完全相同的重复 apply 直接返回 `replayed`，不重复发送/创建；同 op key 不同 body → `ledger_conflict`。
5. **部分执行**：每个操作完成即写入账本（`status/result/request_hash`）；后续操作冲突时保留已完成操作记录并返回 `conflict`，不覆盖冲突目标。
6. **发送前写账 & 崩溃/超时恢复**：发送前先持久化 `status="sent"`；若传输抛 `SendUncertain`（已发送但未收到响应），立即读回核对：确认生效 → 账本标记 `applied` 并继续；确认未生效 → `send_failed`（不盲目重试）；读回不确定 → `needs_reconciliation`。重启后再次 apply 会先按账本 `sent/needs_reconciliation` 逐项读回 reconciled，全部核实后返回 `applied`（reconciled），不重复发送。
7. **真实传输**：`PenpotTransport` 只编译白名单操作（`create_rect/update_rect/update_text/delete_shape`）为 Penpot Plugin API 调用，JS 层再次强制 `engine_managed === "true"`，绝不执行原始输入 JS。

## 测试覆盖（必测四项）

| 必测 | 测试方法 | 结果 |
|---|---|---|
| 过期快照（stale snapshot） | `test_stale_snapshot_rejects_before_any_write` + 真实场景 `cs-real-2`：审批后外部新增形状 → `stale_snapshot`、目标未创建 | 通过 |
| 重复操作（duplicate operation） | `test_duplicate_operation_and_ledger_conflict` + 真实场景：重复 apply → `replayed`，op 标记形状数=1；不同 body 同 key → `ledger_conflict` | 通过 |
| 崩溃/发送后超时（crash-after-send） | `test_crash_after_send_reconciles_by_readback`、`test_crash_after_send_inconclusive_needs_reconciliation_then_restart` + 真实场景 `cs-real-5/6`：读回确认生效；不确定→`needs_reconciliation`，重启读回恢复，无重复 | 通过 |
| 人工编辑冲突（manual-edit conflict） | `test_manual_edit_conflict_partial_execution` + 真实场景 `cs-real-4`：两操作执行中人工修改第二目标 → `conflict`，第一操作保留、第二目标不被覆盖；`test_user_node_is_never_overwritten` 拒绝覆盖用户节点 | 通过 |

其他：审批绑定失效、逐操作 request hash/result 账本、真实 Penpot 往返（创建/读回/清理）均在真实文件中验证，测试后临时页已删除，文件 `DIW Phase0 Probe` 无测试残留。
