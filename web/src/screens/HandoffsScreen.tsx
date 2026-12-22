import {defineComponent,  computed, onMounted, ref, watch } from 'vue'
import { getJson } from '../api'
import { useAppStore } from '../store'
import type { Bundle } from '../types'
import PageHeader from '../components/PageHeader'
import EmptyState from '../components/EmptyState'
import { HandoffPanel } from '../components/HandoffPanel'

export default defineComponent({
  name: 'HandoffsScreen',
  setup() {
    const store = useAppStore()
    const selectedProjectId = ref('')
    const bundle = ref<Bundle | null>(null)
    const loading = ref(false)
    const projects = computed(() => store.state.projects)

    async function load() {
      if (!selectedProjectId.value) { bundle.value = null; return }
      loading.value = true
      try {
        bundle.value = await getJson<Bundle>(`/api/v1/projects/${encodeURIComponent(selectedProjectId.value)}/bundle`)
      } catch (err) {
        bundle.value = null
        store.notify(store.errorMessage(err), 'error')
      } finally {
        loading.value = false
      }
    }

    onMounted(() => {
      if (!store.state.projects.length) void store.refreshProjects()
    })
    watch(projects, (list) => {
      if (!selectedProjectId.value && list.length) {
        selectedProjectId.value = list[0].id
        void load()
      }
    }, { immediate: true })
    watch(selectedProjectId, load)

    return () => (
      <div class="page">
        <PageHeader
          eyebrow="交付"
          title="Handoff"
          description="导出并查看项目的交接包版本，确保设计意图、证据与验收记录可追溯。"
        />
        {projects.value.length === 0 ? (
          <EmptyState title="还没有项目" description="请先创建项目并完成设计工作流，再导出 Handoff。">
            <v-btn color="primary" onClick={() => (window.location.hash = '#/projects')}>前往项目</v-btn>
          </EmptyState>
        ) : (
          <>
            <section class="panel">
              <div class="form-grid">
                <v-select
                  v-model={selectedProjectId.value}
                  label="选择项目"
                  items={projects.value.map((p) => ({ title: p.name, value: p.id }))}
                />
              </div>
            </section>
            {loading.value && !bundle.value ? (
              <div class="loading-block"><v-progress-circular indeterminate color="primary" /> 正在加载项目…</div>
            ) : bundle.value ? (
              <HandoffPanel
                projectId={bundle.value.project.id}
                handoffs={bundle.value.handoffs}
                onSaved={load}
              />
            ) : null}
          </>
        )}
      </div>
    )
  },
})
