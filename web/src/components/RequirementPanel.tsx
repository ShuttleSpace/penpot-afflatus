import { computed, ref, watch } from 'vue'
import { callTool, postJson } from '../api'
import { useAppStore } from '../store'
import { linesText, splitLines } from '../format'
import type { Brief, RequirementAnalysis } from '../types'

const requirementKey = (projectId: string) => `diw-requirement-${projectId}`
const referencesKey = (projectId: string) => `diw-references-${projectId}`

export function RequirementPanel(props: { projectId: string; brief: Brief | null; onSaved?: () => void; onGoReferences?: () => void }) {
  const store = useAppStore()
  const requirement = ref(localStorage.getItem(requirementKey(props.projectId)) ?? '')
  const facts = ref('')
  const assumptions = ref('')
  const unknowns = ref('')
  const analysis = ref<RequirementAnalysis | null>(null)
  const analyzing = ref(false)
  const saving = ref(false)
  const error = ref('')

  const selectedReferences = ref<string[]>([])
  function loadReferences() {
    try {
      const rows = JSON.parse(localStorage.getItem(referencesKey(props.projectId)) ?? '[]')
      selectedReferences.value = Array.isArray(rows) ? rows.map((r) => String(r.title || r)) : []
    } catch { selectedReferences.value = [] }
  }
  loadReferences()

  function reset() {
    facts.value = linesText(props.brief?.facts)
    assumptions.value = linesText(props.brief?.assumptions)
    unknowns.value = linesText(props.brief?.unknowns)
  }
  watch(() => props.brief, reset, { immediate: true, deep: true })

  const providerReady = computed(() => store.state.health !== null)
  const hasBrief = computed(() => Boolean(props.brief))

  async function analyze() {
    error.value = ''
    if (!requirement.value.trim()) {
      error.value = '请先输入项目需求。'
      return
    }
    analyzing.value = true
    try {
      const result = await postJson<RequirementAnalysis>(`/api/v1/projects/${encodeURIComponent(props.projectId)}/brief/analyze`, {
        input: requirement.value.trim(),
      })
      analysis.value = result
      facts.value = linesText(result.facts)
      assumptions.value = linesText(result.assumptions)
      unknowns.value = linesText(result.unknowns)
      localStorage.setItem(requirementKey(props.projectId), requirement.value.trim())
      store.notify('需求已分析，请核对后保存', 'success')
    } catch (e) {
      error.value = `${store.errorMessage(e)}。如未配置模型，请到「设置 → 模型与提取」完成配置。`
    } finally {
      analyzing.value = false
    }
  }

  async function save() {
    saving.value = true
    error.value = ''
    try {
      localStorage.setItem(requirementKey(props.projectId), requirement.value.trim())
      await callTool('di_update_design_brief', {
        project_id: props.projectId,
        expected_version: props.brief?.version ?? 0,
        content: {
          facts: splitLines(facts.value),
          assumptions: splitLines(assumptions.value),
          unknowns: splitLines(unknowns.value),
        },
      })
      store.notify('需求说明已保存')
      props.onSaved?.()
    } catch (e) {
      error.value = store.errorMessage(e)
    } finally {
      saving.value = false
    }
  }

  return (
    <div class="stack">
      <section class="panel panel-pad">
        <div class="panel-head">
          <div>
            <h2>输入项目需求</h2>
            <p class="muted">用自然语言描述产品目标、目标用户、核心任务和约束。AI 会整理成可核对的需求说明。</p>
          </div>
          {analysis.value && <span class="meta">模型 {analysis.value.model} · {analysis.value.prompt_version}</span>}
        </div>
        {!providerReady.value && (
          <v-alert type="info" variant="tonal" class="mb-3">本地服务未连接，暂时无法分析需求。</v-alert>
        )}
        {error.value && <v-alert type="error" variant="tonal" class="mb-3">{error.value}</v-alert>}
        <v-textarea
          v-model={requirement.value}
          label="原始需求"
          placeholder="例如：为宠物主人做一个预约洗护的小程序，需要查看附近门店、选择服务时段、管理预约，并能让门店确认订单。"
          rows={5}
          auto-grow
        />
        <div class="actions">
          <v-btn color="primary" prepend-icon="mdi-auto-fix" onClick={analyze} loading={analyzing.value}>AI 分析并整理需求</v-btn>
          <v-btn variant="outlined" onClick={() => props.onGoReferences?.()}>查找相似设计参考</v-btn>
        </div>
        {selectedReferences.value.length > 0 && (
          <div class="reference-note">
            <span class="field-label">已选参考资料</span>
            <div class="row gap wrap">
              {selectedReferences.value.map((title) => <v-chip key={title} size="small" variant="tonal">{title}</v-chip>)}
            </div>
          </div>
        )}
      </section>

      <section class="panel panel-pad">
        <div class="panel-head">
          <div>
            <h2>整理后的需求说明</h2>
            <p class="muted">AI 的输出只是草稿：请删改不准确的内容，确认事实、假设与待确认问题。</p>
          </div>
          {hasBrief.value && <span class="meta">当前版本 v{props.brief?.version}</span>}
        </div>
        <div class="form-stack">
          <v-textarea v-model={facts.value} label="已确认需求与事实" placeholder="每行一条" rows={5} auto-grow />
          <v-textarea v-model={assumptions.value} label="设计假设" placeholder="每行一条" rows={3} auto-grow />
          <v-textarea v-model={unknowns.value} label="待确认问题" placeholder="每行一条" rows={3} auto-grow />
          <div class="actions">
            <v-btn variant="text" onClick={() => { reset(); analysis.value = null }} disabled={saving.value}>恢复已保存版本</v-btn>
            <v-btn color="primary" onClick={save} loading={saving.value}>保存需求说明</v-btn>
          </div>
        </div>
      </section>
    </div>
  )
}
