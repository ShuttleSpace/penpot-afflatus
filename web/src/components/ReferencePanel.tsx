import { onMounted, ref } from 'vue'
import { postJson } from '../api'
import { useAppStore } from '../store'
import { navigate } from '../router'
import { entityTypeLabel } from '../format'
import type { LibraryPage, LibraryRecord } from '../types'
import EmptyState from './EmptyState'

const requirementKey = (projectId: string) => `diw-requirement-${projectId}`
const referencesKey = (projectId: string) => `diw-references-${projectId}`

export function ReferencePanel(props: { projectId: string }) {
  const store = useAppStore()
  const query = ref('')
  const loading = ref(false)
  const searched = ref(false)
  const items = ref<LibraryRecord[]>([])
  const selected = ref<Array<{ entity_type: string; entity_id: string; title: string }>>([])

  try {
    const rows = JSON.parse(localStorage.getItem(referencesKey(props.projectId)) ?? '[]')
    if (Array.isArray(rows)) selected.value = rows
  } catch { selected.value = [] }

  function persist() {
    localStorage.setItem(referencesKey(props.projectId), JSON.stringify(selected.value))
  }
  function isSelected(item: LibraryRecord) {
    return selected.value.some((row) => row.entity_type === item.entity_type && row.entity_id === item.entity_id)
  }
  function toggle(item: LibraryRecord) {
    const index = selected.value.findIndex((row) => row.entity_type === item.entity_type && row.entity_id === item.entity_id)
    if (index >= 0) selected.value.splice(index, 1)
    else selected.value.push({ entity_type: item.entity_type, entity_id: item.entity_id, title: item.title })
    persist()
  }
  async function search() {
    loading.value = true
    try {
      const page = await postJson<LibraryPage>('/api/v1/library/search', {
        text: query.value.trim() || null,
        entity_types: [],
        cursor: null,
        limit: 20,
      })
      items.value = page.items
      searched.value = true
    } catch (e) {
      store.notify(store.errorMessage(e), 'error')
    } finally {
      loading.value = false
    }
  }

  onMounted(() => {
    const req = localStorage.getItem(requirementKey(props.projectId)) ?? ''
    query.value = req.slice(0, 24)
    void search()
  })

  return (
    <section class="panel panel-pad">
      <div class="panel-head">
        <div>
          <h2>从资料库查找相似设计</h2>
          <p class="muted">按当前需求检索已入库的竞品、页面与模式。选中的资料会作为后续 UI 设计的参考。</p>
        </div>
        <v-btn variant="outlined" prepend-icon="mdi-bookshelf" onClick={() => navigate('/library')}>打开资料库</v-btn>
      </div>
      <form class="search-row" onSubmit={(e: Event) => { e.preventDefault(); void search() }}>
        <v-text-field v-model={query.value} label="搜索关键词" placeholder="例如：预约流程、门店列表、订单确认" hide-details />
        <v-btn color="primary" onClick={() => void search()} loading={loading.value}>搜索</v-btn>
      </form>
      {selected.value.length > 0 && (
        <div class="reference-note">
          <span class="field-label">已选参考（{selected.value.length}）</span>
          <div class="row gap wrap">
            {selected.value.map((row) => (
              <v-chip key={`${row.entity_type}-${row.entity_id}`} closable size="small" variant="tonal" onClick:close={() => {
                selected.value = selected.value.filter((x) => !(x.entity_type === row.entity_type && x.entity_id === row.entity_id))
                persist()
              }}>{row.title}</v-chip>
            ))}
          </div>
        </div>
      )}
      {items.value.length === 0 && searched.value && !loading.value ? (
        <EmptyState title="没有找到匹配资料" description="换一个关键词，或先到「资产采集」导入竞品截图和设计资料。" icon="mdi-image-search-outline">
          <v-btn variant="outlined" onClick={() => navigate('/assets')}>去资产采集</v-btn>
        </EmptyState>
      ) : (
        <div class="reference-grid">
          {items.value.map((item) => (
            <article class="reference-card" key={`${item.entity_type}-${item.entity_id}`}>
              <div class="row-between">
                <v-chip size="small" variant="tonal">{entityTypeLabel(item.entity_type)}</v-chip>
                <v-btn
                  variant={isSelected(item) ? 'flat' : 'outlined'}
                  color={isSelected(item) ? 'primary' : undefined}
                  size="small"
                  onClick={() => toggle(item)}
                >{isSelected(item) ? '已纳入参考' : '纳入参考'}</v-btn>
              </div>
              <h3>{item.title}</h3>
              <p class="muted small">{item.body || '暂无摘要'}</p>
              <button type="button" class="link-button" onClick={() => navigate('/library', { entity_type: item.entity_type, entity_id: item.entity_id })}>查看详情</button>
            </article>
          ))}
        </div>
      )}
    </section>
  )
}
