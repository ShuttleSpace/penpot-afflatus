import {defineComponent,  computed, onMounted, ref } from 'vue'
import { getJson, postJson } from '../api'
import { dateShort, entityTypeLabel, percent } from '../format'
import { route } from '../router'
import { errorMessage, notify } from '../store'
import type { LibraryDetail, LibraryPage, LibraryRecord } from '../types'
import PageHeader from '../components/PageHeader'
import EmptyState from '../components/EmptyState'
import JsonBlock from '../components/JsonBlock'
import StatusChip from '../components/StatusChip'

const entityTypes = ['app', 'screen', 'flow', 'pattern', 'style', 'asset']

export default defineComponent({
  name: 'LibraryScreen',
  setup() {
    const text = ref('')
    const selectedTypes = ref<string[]>([])
    const loading = ref(false)
    const loaded = ref(false)
    const error = ref('')
    const items = ref<LibraryRecord[]>([])
    const nextCursor = ref<string | null>(null)
    const detail = ref<LibraryDetail | null>(null)
    const detailLoading = ref(false)

    async function search(cursor?: string, append = false) {
      loading.value = true
      error.value = ''
      try {
        const page = await postJson<LibraryPage>('/api/v1/library/search', {
          text: text.value.trim() || null,
          entity_types: selectedTypes.value,
          cursor: cursor ?? null,
          limit: 30,
        })
        items.value = append ? [...items.value, ...page.items] : page.items
        nextCursor.value = page.next_cursor
        loaded.value = true
      } catch (err) {
        error.value = errorMessage(err)
      } finally {
        loading.value = false
      }
    }

    async function openDetail(item: LibraryRecord) {
      detailLoading.value = true
      try {
        detail.value = await getJson<LibraryDetail>(`/api/v1/library/${encodeURIComponent(item.entity_type)}/${encodeURIComponent(item.entity_id)}`)
      } catch (err) {
        notify(errorMessage(err), 'error')
      } finally {
        detailLoading.value = false
      }
    }

    function toggleType(type: string) {
      const index = selectedTypes.value.indexOf(type)
      if (index >= 0) selectedTypes.value.splice(index, 1)
      else selectedTypes.value.push(type)
    }

    onMounted(() => {
      void search()
      const entityType = route.value.query.entity_type
      const entityId = route.value.query.entity_id
      if (entityType && entityId) {
        void openDetail({ entity_type: entityType, entity_id: entityId } as LibraryRecord)
      }
    })
    const activeTypes = computed(() => selectedTypes.value)

    return () => (
      <div class="page">
        <PageHeader
          eyebrow="资料"
          title="资料库"
          description="检索已获授权并入库的应用、页面、流程、模式、风格与资产。结果按来源策略与索引权限过滤。"
        />

        <section class="panel">
          <form class="search-row" onSubmit={(e: Event) => { e.preventDefault(); void search() }}>
            <v-text-field
              v-model={text.value}
              placeholder="搜索标题、正文或标签，例如：结账流程、空状态"
              prepend-inner-icon="mdi-magnify"
              clearable
              hide-details
              aria-label="搜索资料库"
            />
            <v-btn color="primary" onClick={() => void search()} loading={loading.value}>搜索</v-btn>
          </form>
          <div class="filter-row" role="group" aria-label="按实体类型筛选">
            <span class="muted small">类型</span>
            {entityTypes.map((type) => (
              <button
                key={type}
                type="button"
                class={['filter-chip', activeTypes.value.includes(type) ? 'is-active' : '']}
                onClick={() => toggleType(type)}
              >
                {entityTypeLabel(type)}
              </button>
            ))}
            {activeTypes.value.length > 0 && (
              <button type="button" class="text-button" onClick={() => { selectedTypes.value = []; void search() }}>清除筛选</button>
            )}
          </div>
        </section>

        {error.value && <v-alert type="error" variant="tonal" title="检索失败">{error.value}</v-alert>}

        <div class="split-layout">
          <section class="panel" aria-label="检索结果">
            <div class="panel-head">
              <div>
                <h2>检索结果</h2>
                <p class="muted">{loaded.value ? `共 ${items.value.length} 条已加载` : '输入关键词开始检索'}</p>
              </div>
              <v-btn variant="text" prepend-icon="mdi-refresh" onClick={() => void search()} loading={loading.value}>刷新</v-btn>
            </div>
            {!loading.value && loaded.value && items.value.length === 0 ? (
              <EmptyState title="没有匹配的资料" description="尝试更宽泛的关键词，或清除类型筛选后重试。" icon="mdi-bookshelf" />
            ) : (
              <div class="item-list">
                {items.value.map((item) => (
                  <button
                    type="button"
                    key={`${item.entity_type}-${item.entity_id}`}
                    class={['list-card', 'list-card-button', detail.value?.record.entity_id === item.entity_id ? 'is-selected' : '']}
                    onClick={() => void openDetail(item)}
                  >
                    <div class="row-between">
                      <strong>{item.title || item.entity_id}</strong>
                      <StatusChip status={item.rights_state} />
                    </div>
                    <p class="muted small clamp-2">{item.body || '暂无摘要'}</p>
                    <div class="meta-grid">
                      <span>{entityTypeLabel(item.entity_type)} · <span class="mono">{item.entity_id}</span></span>
                      <span>置信度 {percent(item.confidence)}</span>
                      <span>更新于 {dateShort(item.updated_at)}</span>
                    </div>
                  </button>
                ))}
              </div>
            )}
            {nextCursor.value && (
              <div class="actions center">
                <v-btn variant="outlined" onClick={() => void search(nextCursor.value ?? undefined, true)} loading={loading.value}>加载更多</v-btn>
              </div>
            )}
          </section>

          <aside class="panel detail-panel" aria-label="资料详情">
            <h2>资料详情</h2>
            {detailLoading.value ? (
              <div class="loading-block"><v-progress-circular indeterminate color="primary" size="24" /> 正在加载…</div>
            ) : !detail.value ? (
              <EmptyState title="选择一条资料" description="点击左侧结果查看来源、权限与完整内容。" icon="mdi-file-document-outline" />
            ) : (
              <div class="detail-stack">
                <div>
                  <div class="row gap">
                    <h3>{detail.value.record.title}</h3>
                    <StatusChip status={detail.value.rights_state} />
                  </div>
                  <p class="muted small">
                    {entityTypeLabel(detail.value.record.entity_type)} · <span class="mono">{detail.value.record.entity_id}</span>
                  </p>
                </div>
                <div class="meta-grid">
                  <span>置信度 {percent(detail.value.confidence)}</span>
                  <span>可索引文本 {detail.value.record.can_index_text ? '是' : '否'}</span>
                  <span>更新于 {dateShort(detail.value.record.updated_at)}</span>
                </div>
                {detail.value.record.tags.length > 0 && (
                  <div class="tag-row">{detail.value.record.tags.map((tag) => <span class="tag" key={tag}>{tag}</span>)}</div>
                )}
                <div>
                  <div class="field-label">内容</div>
                  <p class="body-text">{detail.value.record.body || '暂无正文'}</p>
                </div>
                <div>
                  <div class="field-label">来源与权限信息</div>
                  <JsonBlock value={detail.value.provenance} />
                </div>
              </div>
            )}
          </aside>
        </div>
      </div>
    )
  },
})
