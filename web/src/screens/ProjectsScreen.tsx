import { computed, defineComponent, onMounted, ref } from 'vue'
import PageHeader from '../components/PageHeader'
import EmptyState from '../components/EmptyState'
import NativeDialog from '../components/NativeDialog'
import StatusChip from '../components/StatusChip'
import { postJson } from '../api'
import { formatDate } from '../format'
import { navigate } from '../router'
import { errorMessage, notify, refreshHealth, refreshProjects, state } from '../store'
import type { Project } from '../types'

export default defineComponent({
  name: 'ProjectsScreen',
  setup() {
    const query = ref('')
    const createOpen = ref(false)
    const newName = ref('')
    const creating = ref(false)
    const createError = ref('')

    const filtered = computed(() => {
      const text = query.value.trim().toLowerCase()
      if (!text) return state.projects
      return state.projects.filter((project) =>
        project.name.toLowerCase().includes(text) || project.id.toLowerCase().includes(text) || project.status.includes(text),
      )
    })

    const openCreate = () => {
      newName.value = ''
      createError.value = ''
      createOpen.value = true
    }

    const submitCreate = async () => {
      const name = newName.value.trim()
      if (!name) { createError.value = '请填写项目名称。'; return }
      creating.value = true
      createError.value = ''
      try {
        const project = await postJson<Project>('/api/v1/projects', { name })
        state.projects.unshift(project)
        createOpen.value = false
        notify(`已创建项目「${project.name}」`, 'success')
        navigate(`/projects/${project.id}`)
      } catch (error) {
        createError.value = errorMessage(error)
      } finally {
        creating.value = false
      }
    }

    onMounted(() => {
      if (!state.health) void refreshHealth()
      void refreshProjects()
    })

    return () => (
      <div class="page">
        <PageHeader
          eyebrow="Design Intelligence Workbench"
          title="项目"
          description="每个项目围绕一份设计简报组织证据、分析观察、评审问题与交付包。数据保存在本机工作区。"
        >
          <v-btn variant="tonal" prependIcon="mdi-refresh" loading={state.projectsLoading} onClick={() => void refreshProjects()}>
            刷新
          </v-btn>
          <v-btn color="primary" prependIcon="mdi-plus" onClick={openCreate}>新建项目</v-btn>
        </PageHeader>

        <section class="studio-strip panel" aria-label="工作台状态">
          <div class="studio-fact">
            <span class="studio-fact-label">项目</span>
            <span class="studio-fact-value">{state.projects.length}</span>
          </div>
          <div class="studio-fact">
            <span class="studio-fact-label">Penpot 会话</span>
            <span class="studio-fact-value">{state.health?.penpot_configured ? '已配置' : '未配置'}</span>
          </div>
          <div class="studio-fact">
            <span class="studio-fact-label">Handoff 输出</span>
            <span class="studio-fact-value">{state.health?.handoff_configured ? '已配置' : '未配置'}</span>
          </div>
          <div class="studio-fact">
            <span class="studio-fact-label">可用工具</span>
            <span class="studio-fact-value">{state.health?.tools ?? '—'}</span>
          </div>
          <div class="studio-fact studio-fact-note">
            <v-icon icon={state.health ? 'mdi-circle-small' : 'mdi-alert-circle-outline'} size="18" />
            <span>{state.health ? '本地服务运行正常' : '本地服务未连接'}</span>
          </div>
        </section>

        {state.projectsError && (
          <v-alert type="error" variant="tonal" class="mb-4" title="无法读取项目列表">
            {state.projectsError}
          </v-alert>
        )}

        <section class="panel">
          <div class="panel-toolbar">
            <div>
              <h2 class="section-title">全部项目</h2>
              <p class="section-desc">选择项目进入简报、证据、评审与交付工作流。</p>
            </div>
            <v-text-field
              class="project-search"
              modelValue={query.value}
              onUpdate:modelValue={(value: string) => { query.value = value }}
              placeholder="按名称、编号或状态筛选"
              prependInnerIcon="mdi-magnify"
              clearable
              hideDetails
              density="compact"
              aria-label="筛选项目"
            />
          </div>

          {state.projectsLoading && <v-progress-linear indeterminate color="primary" height="2" />}

          {!state.projectsLoading && state.projects.length === 0 && !state.projectsError && (
            <EmptyState
              icon="mdi-folder-plus-outline"
              title="还没有项目"
              description="新建一个项目后，可以维护设计简报、记录分析观察与人工校验、整理评审问题，并导出交接包。"
              actionLabel="新建第一个项目"
              onAction={openCreate}
            />
          )}

          {!state.projectsLoading && state.projects.length > 0 && filtered.value.length === 0 && (
            <EmptyState icon="mdi-magnify" title="没有匹配的项目" description="尝试更换关键词，或清空筛选查看全部项目。" />
          )}

          {filtered.value.length > 0 && (
            <div class="list-panel">
              {filtered.value.map((project: Project) => (
                <button type="button" class="list-row list-button" onClick={() => navigate(`/projects/${project.id}`)}>
                  <div class="list-main">
                    <span class="list-title">{project.name}</span>
                    <span class="list-sub">
                      <span class="mono">{project.id}</span>
                      <span>更新于 {formatDate(project.updated_at)}</span>
                      <span>版本 {project.version}</span>
                    </span>
                  </div>
                  <div class="list-trailing">
                    <StatusChip status={project.status} />
                    <v-icon icon="mdi-chevron-right" size="20" class="muted-icon" />
                  </div>
                </button>
              ))}
            </div>
          )}
        </section>

        <NativeDialog open={createOpen.value} title="新建项目" onClose={() => { if (!creating.value) createOpen.value = false }}>
          {{
            default: () => (
              <form onSubmit={(event: Event) => { event.preventDefault(); void submitCreate() }}>
                <label class="field-label" for="new-project-name">项目名称</label>
                <v-text-field
                  id="new-project-name"
                  modelValue={newName.value}
                  onUpdate:modelValue={(value: string) => { newName.value = value }}
                  placeholder="例如：移动端银行改版研究"
                  autofocus
                  disabled={creating.value}
                  errorMessages={createError.value ? [createError.value] : []}
                  onKeydown={(event: KeyboardEvent) => { if (event.key === 'Enter') void submitCreate() }}
                />
                <p class="muted-xs mt-2">项目创建后会自动生成草稿状态与设计简报工作区。</p>
              </form>
            ),
            actions: () => (
              <>
                <v-btn variant="text" disabled={creating.value} onClick={() => { createOpen.value = false }}>取消</v-btn>
                <v-btn color="primary" loading={creating.value} onClick={() => void submitCreate()}>创建项目</v-btn>
              </>
            ),
          }}
        </NativeDialog>
      </div>
    )
  },
})
