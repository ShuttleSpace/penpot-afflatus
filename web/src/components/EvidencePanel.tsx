import { onMounted, reactive, ref } from 'vue'
import { callTool, getJson, CALLER_SUBJECT } from '../api'
import { capabilityLabel, dateShort, parseJsonInput, percent } from '../format'
import { useAppStore } from '../store'
import type { Activity, AnalysisTask, EvidenceItem, Observation } from '../types'
import EmptyState from './EmptyState'
import JsonBlock from './JsonBlock'
import NativeDialog from './NativeDialog'
import StatusChip from './StatusChip'

export function EvidencePanel(props: { projectId: string }) {
  const store = useAppStore()
  const loading = ref(false)
  const evidence = ref<EvidenceItem[]>([])
  const activity = reactive<Activity>({ tasks: [], observations: [], decisions: [] })

  async function load() {
    loading.value = true
    try {
      const [ev, act] = await Promise.all([
        callTool<EvidenceItem[]>('di_get_evidence', { project_id: props.projectId }),
        getJson<Activity>(`/api/v1/projects/${props.projectId}/activity`),
      ])
      evidence.value = ev
      activity.tasks = act.tasks
      activity.observations = act.observations
      activity.decisions = act.decisions
    } catch (error) {
      store.notify(store.errorMessage(error), 'error')
    } finally {
      loading.value = false
    }
  }
  onMounted(load)

  // 新建分析任务
  const taskOpen = ref(false)
  const taskSaving = ref(false)
  const taskForm = reactive({
    entity_id: '', entity_kind: 'screen', capability: 'ocr', input_ref: '', source_ref: '',
    policy_snapshot_id: '', payload: '{}', confidence: '0.8',
  })
  async function createTask() {
    taskSaving.value = true
    try {
      const payload = parseJsonInput(taskForm.payload)
      const confidence = taskForm.confidence.trim() ? Number(taskForm.confidence) : undefined
      await callTool('di_create_analysis_task', {
        project_id: props.projectId,
        entity_id: taskForm.entity_id.trim(),
        capability: taskForm.capability,
        idempotency_key: `web-${Date.now()}-${taskForm.capability}`,
        input_ref: taskForm.input_ref.trim(),
        source_ref: taskForm.source_ref.trim(),
        policy_snapshot_id: taskForm.policy_snapshot_id.trim(),
        payload,
        confidence,
      })
      store.notify('分析任务已创建')
      taskOpen.value = false
      await load()
    } catch (error) {
      store.notify(store.errorMessage(error), 'error')
    } finally {
      taskSaving.value = false
    }
  }

  // 提交分析结果
  const resultOpen = ref(false)
  const resultSaving = ref(false)
  const resultTask = ref<AnalysisTask | null>(null)
  const resultForm = reactive({ payload: '', confidence: '0.8' })
  function openResult(task: AnalysisTask) {
    resultTask.value = task
    resultForm.payload = '{}'
    resultForm.confidence = '0.8'
    resultOpen.value = true
  }
  async function submitResult() {
    const task = resultTask.value
    if (!task) return
    resultSaving.value = true
    try {
      await callTool('di_submit_analysis_result', {
        project_id: props.projectId,
        entity_id: task.id,
        capability: task.capability,
        idempotency_key: `result-${task.idempotency_key}`,
        input_ref: task.input_ref,
        source_ref: task.source_ref,
        policy_snapshot_id: task.policy_snapshot_id,
        payload: parseJsonInput(resultForm.payload),
        confidence: Number(resultForm.confidence),
      })
      store.notify('分析结果已写入观察记录')
      resultOpen.value = false
      await load()
    } catch (error) {
      store.notify(store.errorMessage(error), 'error')
    } finally {
      resultSaving.value = false
    }
  }

  // 验证 / 驳回
  const verifyOpen = ref(false)
  const verifySaving = ref(false)
  const verifyObs = ref<Observation | null>(null)
  const verifyForm = reactive({ decision: 'verify', rationale: '' })
  function openVerify(obs: Observation, decision: string) {
    verifyObs.value = obs
    verifyForm.decision = decision
    verifyForm.rationale = ''
    verifyOpen.value = true
  }
  async function submitVerify() {
    const obs = verifyObs.value
    if (!obs) return
    verifySaving.value = true
    try {
      await callTool('di_verify_observation', {
        observation_id: obs.id,
        verifier: CALLER_SUBJECT,
        decision: verifyForm.decision,
        rationale: verifyForm.rationale.trim() || '人工复核',
      })
      store.notify(verifyForm.decision === 'verify' ? '观察记录已人工验证' : '观察记录已驳回')
      verifyOpen.value = false
      await load()
    } catch (error) {
      store.notify(store.errorMessage(error), 'error')
    } finally {
      verifySaving.value = false
    }
  }

  // 设计决策
  const decisionOpen = ref(false)
  const decisionSaving = ref(false)
  const decisionForm = reactive({ title: '', decision: '', rationale: '' })
  async function saveDecision() {
    decisionSaving.value = true
    try {
      await callTool('di_save_design_decision', {
        project_id: props.projectId,
        title: decisionForm.title.trim(),
        decision: decisionForm.decision.trim(),
        rationale: decisionForm.rationale.trim(),
      })
      store.notify('设计决策已保存')
      decisionOpen.value = false
      Object.assign(decisionForm, { title: '', decision: '', rationale: '' })
      await load()
    } catch (error) {
      store.notify(store.errorMessage(error), 'error')
    } finally {
      decisionSaving.value = false
    }
  }

  const entityKinds = ['app', 'screen', 'flow', 'pattern', 'style', 'asset']

  return (
    <div class="stack">
      <section class="panel">
        <div class="panel-head">
          <div>
            <h2>证据与观察</h2>
            <p class="muted">分析结果先作为观察记录进入系统，经人工验证后才能作为可信证据使用。</p>
          </div>
          <div class="actions">
            <v-btn variant="outlined" onClick={load} loading={loading.value}>刷新</v-btn>
            <v-btn color="primary" onClick={() => (taskOpen.value = true)}>新建分析任务</v-btn>
          </div>
        </div>

        {activity.tasks.length === 0 && activity.observations.length === 0 && evidence.value.length === 0 && !loading.value ? (
          <EmptyState title="暂无证据" description="创建分析任务，或提交分析结果以生成观察记录。" />
        ) : (
          <div class="evidence-columns">
            <div>
              <h3 class="section-title">分析任务 <span class="count">{activity.tasks.length}</span></h3>
              {activity.tasks.length === 0 ? <p class="muted">还没有分析任务。</p> : (
                <div class="item-list">
                  {activity.tasks.map((task) => (
                    <article class="list-card" key={task.id}>
                      <div class="row-between">
                        <div class="row gap">
                          <StatusChip status={task.status} />
                          <strong>{capabilityLabel(task.capability)}</strong>
                          <span class="muted mono">{task.entity_id}</span>
                        </div>
                        <v-btn size="small" variant="tonal" color="primary" onClick={() => openResult(task)}>提交结果</v-btn>
                      </div>
                      <div class="meta-grid">
                        <span>类型：{task.entity_kind}</span>
                        <span>尝试：{task.attempts}/{task.max_attempts}</span>
                        <span>策略快照：{task.policy_snapshot_id}</span>
                      </div>
                      {task.error && <v-alert type="error" density="compact">{task.error}</v-alert>}
                    </article>
                  ))}
                </div>
              )}
            </div>
            <div>
              <h3 class="section-title">观察记录 <span class="count">{activity.observations.length}</span></h3>
              {activity.observations.length === 0 ? <p class="muted">还没有观察记录。</p> : (
                <div class="item-list">
                  {activity.observations.map((obs) => (
                    <article class="list-card" key={obs.id}>
                      <div class="row-between">
                        <div class="row gap">
                          <StatusChip status={obs.status} />
                          <strong>{obs.provider} / {obs.model}</strong>
                          <span class="confidence">{percent(obs.confidence)}</span>
                        </div>
                        {obs.status === 'extracted' && (
                          <div class="row gap-sm">
                            <v-btn size="small" variant="tonal" color="success" onClick={() => openVerify(obs, 'verify')}>验证</v-btn>
                            <v-btn size="small" variant="tonal" color="error" onClick={() => openVerify(obs, 'reject')}>驳回</v-btn>
                          </div>
                        )}
                      </div>
                      <p class="muted small">实体 {obs.entity_id}（{obs.entity_kind}） · 来源 {obs.source_ref}</p>
                      <JsonBlock value={obs.payload} />
                    </article>
                  ))}
                </div>
              )}
            </div>
          </div>
        )}
      </section>

      <section class="panel">
        <div class="panel-head">
          <div>
            <h2>证据列表</h2>
            <p class="muted">用于支撑设计判断的来源与验证状态。</p>
          </div>
        </div>
        {evidence.value.length === 0 ? <p class="muted">当前项目还没有关联证据。</p> : (
          <div class="item-list">
            {evidence.value.map((item) => (
              <article class="list-card" key={item.id}>
                <div class="row-between">
                  <strong>{item.claim}</strong>
                  <StatusChip status={item.verification_status} />
                </div>
                <div class="meta-grid">
                  <span>来源：{item.source_type} · {item.source_ref}</span>
                  <span>置信度：{percent(item.confidence)}</span>
                  <span>采集：{dateShort(item.captured_at)}</span>
                </div>
              </article>
            ))}
          </div>
        )}
      </section>

      <section class="panel">
        <div class="panel-head">
          <div>
            <h2>设计决策</h2>
            <p class="muted">记录关键取舍及其理由，供评审与交付追溯。</p>
          </div>
          <v-btn color="primary" variant="tonal" onClick={() => (decisionOpen.value = true)}>记录决策</v-btn>
        </div>
        {activity.decisions.length === 0 ? <p class="muted">尚未记录设计决策。</p> : (
          <div class="item-list">
            {activity.decisions.map((item) => (
              <article class="list-card" key={item.id}>
                <div class="row-between">
                  <strong>{item.title}</strong>
                  <StatusChip status={item.status} />
                </div>
                <p>{item.decision}</p>
                <p class="muted">理由：{item.rationale}</p>
              </article>
            ))}
          </div>
        )}
      </section>

      <NativeDialog open={taskOpen.value} title="新建分析任务" onClose={() => (taskOpen.value = false)}>
        <div class="form-stack">
          <v-text-field v-model={taskForm.entity_id} label="实体 ID" placeholder="例如 asset-001 或 screen-login" />
          <v-select v-model={taskForm.entity_kind} label="实体类型" items={entityKinds} />
          <v-select v-model={taskForm.capability} label="能力" items={[
            { title: 'OCR 文字识别', value: 'ocr' },
            { title: '视觉理解', value: 'vision' },
            { title: '向量嵌入', value: 'embedding' },
          ]} />
          <v-text-field v-model={taskForm.input_ref} label="输入引用" placeholder="asset://... 或本地引用" />
          <v-text-field v-model={taskForm.source_ref} label="来源引用" placeholder="来源页面或文件路径" />
          <v-text-field v-model={taskForm.policy_snapshot_id} label="策略快照 ID" placeholder="pol-..." />
          <v-textarea v-model={taskForm.payload} label="任务参数（JSON）" rows={3} />
          <v-text-field v-model={taskForm.confidence} label="预期置信度（0–1）" type="number" step="0.05" min="0" max="1" />
        </div>
        {{
          actions: () => (
            <>
              <v-btn variant="text" onClick={() => (taskOpen.value = false)} disabled={taskSaving.value}>取消</v-btn>
              <v-btn color="primary" onClick={createTask} loading={taskSaving.value}>创建任务</v-btn>
            </>
          ),
        }}
      </NativeDialog>

      <NativeDialog open={resultOpen.value} title="提交分析结果" onClose={() => (resultOpen.value = false)}>
        <div class="form-stack">
          <p class="muted">任务：{resultTask.value?.id} · {capabilityLabel(resultTask.value?.capability ?? '')}</p>
          <v-textarea v-model={resultForm.payload} label="结果内容（JSON）" placeholder='{"summary":"..."}' rows={8} />
          <v-text-field v-model={resultForm.confidence} label="置信度（0–1）" type="number" step="0.05" min="0" max="1" />
        </div>
        {{
          actions: () => (
            <>
              <v-btn variant="text" onClick={() => (resultOpen.value = false)} disabled={resultSaving.value}>取消</v-btn>
              <v-btn color="primary" onClick={submitResult} loading={resultSaving.value}>提交结果</v-btn>
            </>
          ),
        }}
      </NativeDialog>

      <NativeDialog open={verifyOpen.value} title={verifyForm.decision === 'verify' ? '人工验证观察记录' : '驳回观察记录'} onClose={() => (verifyOpen.value = false)}>
        <div class="form-stack">
          <p class="muted">观察记录：{verifyObs.value?.id}</p>
          <v-textarea v-model={verifyForm.rationale} label="复核说明" placeholder="说明验证或驳回的依据" rows={3} />
        </div>
        {{
          actions: () => (
            <>
              <v-btn variant="text" onClick={() => (verifyOpen.value = false)} disabled={verifySaving.value}>取消</v-btn>
              <v-btn color={verifyForm.decision === 'verify' ? 'success' : 'error'} onClick={submitVerify} loading={verifySaving.value}>
                {verifyForm.decision === 'verify' ? '确认验证' : '确认驳回'}
              </v-btn>
            </>
          ),
        }}
      </NativeDialog>

      <NativeDialog open={decisionOpen.value} title="记录设计决策" onClose={() => (decisionOpen.value = false)}>
        <div class="form-stack">
          <v-text-field v-model={decisionForm.title} label="决策标题" placeholder="例如：主操作使用底部固定按钮" />
          <v-textarea v-model={decisionForm.decision} label="决策内容" rows={3} />
          <v-textarea v-model={decisionForm.rationale} label="理由" rows={3} />
        </div>
        {{
          actions: () => (
            <>
              <v-btn variant="text" onClick={() => (decisionOpen.value = false)} disabled={decisionSaving.value}>取消</v-btn>
              <v-btn color="primary" onClick={saveDecision} loading={decisionSaving.value}>保存决策</v-btn>
            </>
          ),
        }}
      </NativeDialog>
    </div>
  )
}
