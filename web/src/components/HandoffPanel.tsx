import { reactive, ref } from 'vue'
import { callTool } from '../api'
import { dateShort, formatBytes, linesText, parseJsonInput } from '../format'
import { useAppStore } from '../store'
import type { HandoffSummary } from '../types'
import EmptyState from './EmptyState'
import JsonBlock from './JsonBlock'

export function HandoffPanel(props: { projectId: string; handoffs: HandoffSummary[]; onSaved?: () => void }) {
  const store = useAppStore()
  const saving = ref(false)
  const result = ref<unknown>(null)
  const form = reactive({ baseline_id: '', idempotency_key: `web-handoff-${Date.now()}` })

  async function exportHandoff() {
    if (!form.baseline_id.trim()) {
      store.notify('请填写用于导出的基线 ID', 'error')
      return
    }
    saving.value = true
    try {
      const response = await callTool('di_export_handoff', {
        project_id: props.projectId,
        baseline_id: form.baseline_id.trim(),
        idempotency_key: form.idempotency_key.trim() || `web-handoff-${Date.now()}`,
      })
      result.value = response
      store.notify('Handoff 已导出')
      props.onSaved?.()
    } catch (error) {
      store.notify(store.errorMessage(error), 'error')
    } finally {
      saving.value = false
    }
  }

  return (
    <div class="stack">
      <section class="panel">
        <div class="panel-head">
          <div>
            <h2>导出 Handoff</h2>
            <p class="muted">基于已冻结的基线版本生成可校验交付包，导出过程需要合法的基线与策略快照。</p>
          </div>
        </div>
        <div class="form-grid">
          <v-text-field v-model={form.baseline_id} label="基线 ID" placeholder="bas-..." />
          <v-text-field v-model={form.idempotency_key} label="幂等键" placeholder="每次导出唯一" />
        </div>
        <div class="actions">
          <v-btn color="primary" onClick={exportHandoff} loading={saving.value}>导出交付包</v-btn>
        </div>
        {result.value && (
          <div class="result-panel">
            <div class="field-label">导出结果</div>
            <JsonBlock value={result.value} />
          </div>
        )}
      </section>

      <section class="panel">
        <div class="panel-head">
          <div>
            <h2>历史交付版本</h2>
            <p class="muted">每次成功导出都会生成一个不可变版本，可追溯到项目当前状态。</p>
          </div>
        </div>
        {props.handoffs.length === 0 ? (
          <EmptyState title="暂无 Handoff" description="完成评审与基线冻结后，在这里生成交付包。" />
        ) : (
          <div class="item-list">
            {props.handoffs.map((item) => (
              <article class="list-card" key={item.version}>
                <div class="row-between">
                  <strong>版本 v{item.version}</strong>
                  <span class="muted small">{dateShort(item.created_at)}</span>
                </div>
                <div class="meta-grid">
                  <span>相对路径：<span class="mono">{item.relative_path}</span></span>
                  <span>文件数：{item.artifact_count}</span>
                </div>
              </article>
            ))}
          </div>
        )}
      </section>
    </div>
  )
}
