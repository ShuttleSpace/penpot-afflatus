import { ref } from 'vue'
import { callTool, postJson } from '../api'
import { useAppStore } from '../store'
import { linesText, splitLines } from '../format'
import type { Brief, RequirementAnalysis } from '../types'

export function AiReviewPanel(props: { projectId: string; brief: Brief | null; onSaved?: () => void }) {
  const store = useAppStore()
  const feedback = ref('')
  const loading = ref(false)
  const saving = ref(false)
  const result = ref<RequirementAnalysis | null>(null)
  const error = ref('')

  async function revise() {
    error.value = ''
    if (!feedback.value.trim()) { error.value = '请填写评审反馈或修改意见。'; return }
    loading.value = true
    try {
      const existing = localStorage.getItem(`diw-requirement-${props.projectId}`) || linesText(props.brief?.facts)
      result.value = await postJson<RequirementAnalysis>(`/api/v1/projects/${encodeURIComponent(props.projectId)}/brief/revise`, {
        input: existing,
        feedback: feedback.value.trim(),
      })
      store.notify('AI 已给出修订建议，请确认后再应用', 'success')
    } catch (e) { error.value = `${store.errorMessage(e)}。请确认已在「设置 → 模型与提取」配置云端模型。` } finally { loading.value = false }
  }

  async function apply() {
    if (!result.value) return
    saving.value = true
    try {
      await callTool('di_update_design_brief', {
        project_id: props.projectId,
        expected_version: props.brief?.version ?? 0,
        content: {
          facts: splitLines(linesText(result.value.facts)),
          assumptions: splitLines(linesText(result.value.assumptions)),
          unknowns: splitLines(linesText(result.value.unknowns)),
        },
      })
      store.notify('修订后的需求说明已保存')
      result.value = null
      feedback.value = ''
      props.onSaved?.()
    } catch (e) { store.notify(store.errorMessage(e), 'error') } finally { saving.value = false }
  }

  return (
    <section class="panel panel-pad">
      <div class="panel-head">
        <div>
          <h2>让 AI 结合反馈修改需求</h2>
          <p class="muted">针对需求或 Penpot 设计稿写下修改意见，AI 会基于当前需求整理修订版，由你确认后保存。</p>
        </div>
      </div>
      {error.value && <v-alert type="error" variant="tonal" class="mb-3">{error.value}</v-alert>}
      <v-textarea v-model={feedback.value} label="评审反馈 / 修改意见" rows={3} placeholder="例如：预约流程还缺少取消预约和改期，需要补充对应页面与状态。" />
      <div class="actions">
        <v-btn color="primary" onClick={() => void revise()} loading={loading.value}>生成修订建议</v-btn>
      </div>
      {result.value && (
        <div class="form-stack mt-3">
          <v-alert type="info" variant="tonal">以下为 AI 修订草稿：需求与事实 {result.value.facts.length} 条 · 假设 {result.value.assumptions.length} 条 · 待确认 {result.value.unknowns.length} 条。</v-alert>
          <v-textarea model-value={linesText(result.value.facts)} label="已确认需求与事实" rows={4} readonly />
          <v-textarea model-value={linesText(result.value.assumptions)} label="设计假设" rows={2} readonly />
          <v-textarea model-value={linesText(result.value.unknowns)} label="待确认问题" rows={2} readonly />
          <div class="actions">
            <v-btn variant="text" onClick={() => (result.value = null)}>放弃</v-btn>
            <v-btn color="primary" onClick={() => void apply()} loading={saving.value}>应用到需求说明</v-btn>
          </div>
        </div>
      )}
    </section>
  )
}
