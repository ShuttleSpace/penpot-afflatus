import { defineComponent, computed, onMounted, ref } from 'vue'
import { callTool, getJson } from '../api'
import { useAppStore } from '../store'
import type { ToolInfo } from '../types'
import EmptyState from './EmptyState'
import JsonBlock from './JsonBlock'
import NativeDialog from './NativeDialog'

export default defineComponent({
  name: 'McpToolsPanel',
  setup() {
    const store = useAppStore()
    const tools = ref<ToolInfo[]>([])
    const loading = ref(false)
    const query = ref('')
    const capability = ref('')
    const selected = ref<ToolInfo | null>(null)
    const argsText = ref('{}')
    const result = ref<unknown>(null)
    const error = ref('')
    const calling = ref(false)

    async function load() {
      loading.value = true
      try {
        const res = await getJson<{ tools: ToolInfo[] }>('/api/v1/catalog')
        tools.value = res.tools
      } catch (err) {
        store.notify(store.errorMessage(err), 'error')
      } finally {
        loading.value = false
      }
    }

    onMounted(() => void load())

    const capabilities = computed(() => Array.from(new Set(tools.value.map((t) => t.capability))).sort())
    const filtered = computed(() => {
      const text = query.value.trim().toLowerCase()
      return tools.value.filter((tool) => {
        if (capability.value && tool.capability !== capability.value) return false
        if (!text) return true
        return (
          tool.name.toLowerCase().includes(text) ||
          tool.description.toLowerCase().includes(text) ||
          tool.use_case.toLowerCase().includes(text)
        )
      })
    })

    function openCall(tool: ToolInfo) {
      selected.value = tool
      argsText.value = '{}'
      result.value = null
      error.value = ''
    }

    async function execute() {
      if (!selected.value) return
      error.value = ''
      calling.value = true
      try {
        const args = JSON.parse(argsText.value || '{}')
        result.value = await callTool(selected.value.name, args)
        store.notify(`${selected.value.name} 调用成功`, 'success')
      } catch (err) {
        error.value = store.errorMessage(err)
      } finally {
        calling.value = false
      }
    }

    return () => (
      <section class="panel" style={{ marginTop: '20px' }}>
        <div class="panel-head">
          <div>
            <h2>MCP 工具</h2>
            <p class="muted">本地 MCP/API 工具目录。写操作仍受领域规则、人工确认与权限约束。</p>
          </div>
          <v-btn variant="outlined" prepend-icon="mdi-refresh" onClick={() => void load()} loading={loading.value}>
            刷新目录
          </v-btn>
        </div>

        <div class="search-row">
          <v-text-field
            v-model={query.value}
            placeholder="按工具名、用途或说明筛选"
            prepend-inner-icon="mdi-magnify"
            hide-details
            clearable
          />
          <v-select
            v-model={capability.value}
            items={[{ title: '全部能力', value: '' }, ...capabilities.value.map((c) => ({ title: c, value: c }))]}
            hide-details
            class="cap-select"
          />
        </div>

        {tools.value.length === 0 && !loading.value ? (
          <EmptyState title="没有可用工具" description="本地服务未返回工具目录。" />
        ) : (
          <div class="tool-grid">
            {filtered.value.map((tool) => (
              <article class="panel tool-card" key={tool.name}>
                <div class="row-between">
                  <strong class="mono tool-name">{tool.name}</strong>
                  <span class={['access-badge', tool.access === 'read' ? 'read' : 'write']}>
                    {tool.access === 'read' ? '只读' : '受控写入'}
                  </span>
                </div>
                <p class="tool-desc">{tool.description}</p>
                <div class="meta-grid">
                  <span>用例：<span class="mono">{tool.use_case}</span></span>
                  <span>能力：{tool.capability}</span>
                </div>
                <div class="actions">
                  <v-btn size="small" variant="outlined" onClick={() => openCall(tool)}>调用</v-btn>
                </div>
              </article>
            ))}
          </div>
        )}

        <NativeDialog
          open={Boolean(selected.value)}
          title={`调用 ${selected.value?.name ?? ''}`}
          width="680px"
          onClose={() => (selected.value = null)}
        >
          {selected.value && (
            <div class="form-stack">
              <p class="muted">{selected.value.description}</p>
              <label class="field-label" for="tool-args">参数（JSON）</label>
              <v-textarea id="tool-args" v-model={argsText.value} rows={10} class="mono-input" spellcheck={false} />
              {error.value && <v-alert type="error" variant="tonal">{error.value}</v-alert>}
              {result.value !== null && (
                <div>
                  <div class="field-label">返回结果</div>
                  <JsonBlock value={result.value} />
                </div>
              )}
            </div>
          )}
          {{
            actions: () => (
              <>
                <v-btn variant="text" onClick={() => (selected.value = null)}>关闭</v-btn>
                <v-btn color="primary" onClick={() => void execute()} loading={calling.value}>执行</v-btn>
              </>
            ),
          }}
        </NativeDialog>
      </section>
    )
  },
})
