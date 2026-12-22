import { defineComponent, onMounted, ref, watch } from 'vue'
import { getJson } from '../api'
import { useAppStore } from '../store'
import { navigate, route } from '../router'
import type { Bundle } from '../types'
import PageHeader from '../components/PageHeader'
import StatusChip from '../components/StatusChip'
import { RequirementPanel } from '../components/RequirementPanel'
import { ReferencePanel } from '../components/ReferencePanel'
import { PenpotStagePanel } from '../components/PenpotStagePanel'
import { EvidencePanel } from '../components/EvidencePanel'
import { AiReviewPanel } from '../components/AiReviewPanel'
import { ReviewPanel } from '../components/ReviewPanel'
import { HandoffPanel } from '../components/HandoffPanel'
import EmptyState from '../components/EmptyState'

type Stage = 'requirement' | 'references' | 'design' | 'review' | 'handoff'
const stages: { id: Stage; step: string; label: string; hint: string; icon: string }[] = [
  { id: 'requirement', step: '01', label: '定义需求', hint: '输入需求，AI 分析与人工确认', icon: 'mdi-text-box-edit-outline' },
  { id: 'references', step: '02', label: '设计参考', hint: '从资料库查找相似设计', icon: 'mdi-bookshelf' },
  { id: 'design', step: '03', label: '原型与设计', hint: '在 Penpot 中制作界面', icon: 'mdi-palette-swatch-outline' },
  { id: 'review', step: '04', label: '评审与迭代', hint: '与 AI / 团队反复修改', icon: 'mdi-comment-check-outline' },
  { id: 'handoff', step: '05', label: '交付 Coding Agent', hint: '导出设计稿与规范交付包', icon: 'mdi-package-variant-closed' },
]

export default defineComponent({
  name: 'ProjectScreen',
  setup() {
    const store = useAppStore()
    const bundle = ref<Bundle | null>(null)
    const loading = ref(false)
    const stage = ref<Stage>('requirement')

    const projectId = () => (route.value.segments[0] === 'projects' ? route.value.segments[1] ?? '' : '')

    async function load() {
      const id = projectId()
      if (!id) return
      loading.value = true
      try {
        bundle.value = await getJson<Bundle>(`/api/v1/projects/${encodeURIComponent(id)}/bundle`)
      } catch (error) {
        bundle.value = null
        store.notify(store.errorMessage(error), 'error')
      } finally {
        loading.value = false
      }
    }

    onMounted(load)
    watch(() => route.value.path, load)

    return () => {
      const id = projectId()
      const b = bundle.value
      return (
        <div class="page">
          <div class="breadcrumb">
            <a href="#/projects" onClick={(e: MouseEvent) => { e.preventDefault(); navigate('/projects') }}>项目</a>
            <span>/</span>
            <span>{b?.project.name ?? id}</span>
          </div>

          {!id ? (
            <EmptyState title="未选择项目" description="请从项目列表进入一个项目。" />
          ) : loading.value && !b ? (
            <div class="loading-block"><v-progress-circular indeterminate color="primary" /> 正在加载项目…</div>
          ) : !b ? (
            <EmptyState title="项目不可用" description="项目不存在或加载失败，请返回项目列表重试。">
              <v-btn color="primary" onClick={() => navigate('/projects')}>返回项目列表</v-btn>
            </EmptyState>
          ) : (
            <>
              <PageHeader
                title={b.project.name}
                description={`从需求到可交付设计：项目版本 v${b.project.version} · 创建于 ${b.project.created_at.slice(0, 10)}`}
              >
                {{
                  actions: () => (
                    <>
                      <StatusChip status={b.project.status} />
                      <v-btn variant="outlined" onClick={load} loading={loading.value}>刷新</v-btn>
                    </>
                  ),
                }}
              </PageHeader>

              <div class="stage-rail" role="tablist" aria-label="项目流程">
                {stages.map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    role="tab"
                    aria-selected={stage.value === item.id}
                    class={['stage-card', stage.value === item.id ? 'is-active' : '']}
                    onClick={() => (stage.value = item.id)}
                  >
                    <span class="stage-index">{item.step}</span>
                    <div class="stage-copy">
                      <strong>{item.label}</strong>
                      <span>{item.hint}</span>
                    </div>
                    {item.id === 'review' && b.reviews.length > 0 && <span class="tab-count">{b.reviews.length}</span>}
                    {item.id === 'handoff' && b.handoffs.length > 0 && <span class="tab-count">{b.handoffs.length}</span>}
                  </button>
                ))}
              </div>

              <div class="stage-panel" role="tabpanel">
                {stage.value === 'requirement' && (
                  <RequirementPanel projectId={id} brief={b.brief} onSaved={load} onGoReferences={() => (stage.value = 'references')} />
                )}
                {stage.value === 'references' && <ReferencePanel projectId={id} />}
                {stage.value === 'design' && <PenpotStagePanel projectId={id} />}
                {stage.value === 'review' && (
                  <div class="stack">
                    <section class="panel panel-pad">
                      <h2>与 AI 反复评审需求与设计</h2>
                      <p class="muted">记录真实反馈或修改要求；需要调整需求时回到「定义需求」重新输入并让 AI 分析，确认后再继续设计。</p>
                      <div class="row gap wrap mt-2">
                        <v-btn variant="outlined" onClick={() => (stage.value = 'requirement')}>返回修改需求</v-btn>
                        <v-btn variant="outlined" onClick={() => navigate('/penpot')}>继续修改 Penpot 设计</v-btn>
                      </div>
                    </section>
                    <AiReviewPanel projectId={id} brief={b.brief} onSaved={load} />
                    <ReviewPanel projectId={id} issues={b.reviews} onSaved={load} />
                    <EvidencePanel projectId={id} />
                  </div>
                )}
                {stage.value === 'handoff' && (
                  <div class="stack">
                    <section class="panel panel-pad">
                      <h2>交付给 Coding Agent</h2>
                      <p class="muted">交付内容包括：可在 Penpot 查看的设计稿、界面原型说明、设计语言规范（颜色、字体、间距、组件）、评审结论与验收要求。Coding Agent 可据此实现前端界面。</p>
                    </section>
                    <HandoffPanel projectId={id} handoffs={b.handoffs} onSaved={load} />
                  </div>
                )}
              </div>
            </>
          )}
        </div>
      )
    }
  },
})
