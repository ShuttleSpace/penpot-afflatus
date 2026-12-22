import { computed, defineComponent, onMounted, reactive, ref } from 'vue'
import { getJson, putJson } from '../api'
import { route, navigate } from '../router'
import { useAppStore } from '../store'
import PageHeader from '../components/PageHeader'
import StatusChip from '../components/StatusChip'
import McpToolsPanel from '../components/McpToolsPanel'

interface ExtractionSettings {
  mode: string
  localCommand: string
  localArgs: string[]
  cloudEndpoint: string
  cloudModel: string
  cloudPromptVersion: string
  agentInstructions: string
  externalEnabled: boolean
  hasApiKey: boolean
  updatedAt?: string | null
}
const MODES = [
  { title: '关闭自动分析（仅人工填写）', value: 'disabled' },
  { title: '本地命令（本机 OCR / 视觉模型）', value: 'local_command' },
  { title: '云端 OpenAI 兼容模型', value: 'cloud_api' },
  { title: '外部 Agent 分析', value: 'agent_delegated' },
]

export default defineComponent({
  name: 'SettingsScreen',
  setup() {
    const store = useAppStore()
    const sub = computed(() => route.value.segments[1] ?? '')
    const health = computed(() => store.state.health)
    const loading = ref(false)
    const saving = ref(false)
    const message = ref('')
    const error = ref('')
    const form = reactive({
      mode: 'disabled', localCommand: '', localArgsText: '', cloudEndpoint: '', cloudModel: '',
      cloudPromptVersion: 'extract-ui-v1', agentInstructions: '', externalEnabled: false,
      apiKey: '', clearApiKey: false, hasApiKey: false,
    })

    async function loadProvider() {
      loading.value = true
      error.value = ''
      try {
        const data = await getJson<ExtractionSettings>('/api/v1/settings/extraction')
        form.mode = data.mode
        form.localCommand = data.localCommand
        form.localArgsText = (data.localArgs ?? []).join('\n')
        form.cloudEndpoint = data.cloudEndpoint
        form.cloudModel = data.cloudModel
        form.cloudPromptVersion = data.cloudPromptVersion || 'extract-ui-v1'
        form.agentInstructions = data.agentInstructions
        form.externalEnabled = data.externalEnabled
        form.hasApiKey = data.hasApiKey
      } catch (e) { error.value = store.errorMessage(e) } finally { loading.value = false }
    }

    async function saveProvider() {
      saving.value = true
      message.value = ''
      error.value = ''
      try {
        const payload = {
          mode: form.mode,
          localCommand: form.localCommand.trim(),
          localArgs: form.localArgsText.split('\n').map((l) => l.trim()).filter(Boolean),
          cloudEndpoint: form.cloudEndpoint.trim(),
          cloudModel: form.cloudModel.trim(),
          cloudPromptVersion: form.cloudPromptVersion.trim() || 'extract-ui-v1',
          agentInstructions: form.agentInstructions.trim(),
          externalEnabled: form.externalEnabled,
          apiKey: form.apiKey.trim() || undefined,
          clearApiKey: form.clearApiKey,
        }
        const data = await putJson<ExtractionSettings>('/api/v1/settings/extraction', payload)
        form.hasApiKey = data.hasApiKey
        form.apiKey = ''
        form.clearApiKey = false
        message.value = '模型与提取配置已保存'
      } catch (e) { error.value = store.errorMessage(e) } finally { saving.value = false }
    }

    onMounted(() => { void refreshHealth(); void loadProvider() })
    function refreshHealth() { return store.refreshHealth() }

    function renderHub() {
      return (
        <>
          <PageHeader title="设置" description="管理模型、Penpot 连接、MCP 工具与界面偏好。" />
          <div class="settings-cards">
            <article class="settings-card" role="button" tabindex={0} onClick={() => navigate('/settings/extraction')} onKeydown={(e: KeyboardEvent) => e.key === 'Enter' && navigate('/settings/extraction')}>
              <div class="settings-card-icon"><v-icon icon="mdi-brain" size="26" /></div>
              <div>
                <h2>模型与提取</h2>
                <p class="muted">配置需求分析、截图 OCR / 视觉提取所用的本地或云端模型与 API Key。</p>
              </div>
              <v-icon icon="mdi-chevron-right" />
            </article>
            <article class="settings-card" role="button" tabindex={0} onClick={() => navigate('/penpot')} onKeydown={(e: KeyboardEvent) => e.key === 'Enter' && navigate('/penpot')}>
              <div class="settings-card-icon"><v-icon icon="mdi-palette-swatch-outline" size="26" /></div>
              <div>
                <h2>Penpot 连接</h2>
                <p class="muted">在 Penpot 工作区配置会话、探测本地服务并刷新文件列表。</p>
              </div>
              <v-icon icon="mdi-chevron-right" />
            </article>
            <article class="settings-card" role="button" tabindex={0} onClick={() => navigate('/settings/mcp')} onKeydown={(e: KeyboardEvent) => e.key === 'Enter' && navigate('/settings/mcp')}>
              <div class="settings-card-icon"><v-icon icon="mdi-api" size="26" /></div>
              <div>
                <h2>MCP 工具</h2>
                <p class="muted">查看服务端提供的工具目录，并调试单个工具调用。</p>
              </div>
              <v-icon icon="mdi-chevron-right" />
            </article>
          </div>
          <div class="two-column" style={{ marginTop: '20px' }}>
            <section class="panel panel-pad">
              <div class="panel-head">
                <div><h2>外观</h2><p class="muted">主题偏好保存在当前浏览器。</p></div>
                <v-btn variant="outlined" onClick={() => store.toggleTheme()}>切换主题</v-btn>
              </div>
              <p class="muted small">当前：{store.state.theme === 'dark' ? '深色' : '浅色'} · 简体中文</p>
            </section>
            <section class="panel panel-pad">
              <div class="panel-head">
                <div><h2>本地服务</h2><p class="muted">服务仅监听本机地址，数据保存在本地工作区。</p></div>
                <v-btn variant="tonal" onClick={() => void store.refreshHealth()} loading={store.state.healthLoading}>检查连接</v-btn>
              </div>
              {store.state.healthError && <v-alert type="error" variant="tonal" class="mb-3">{store.state.healthError}</v-alert>}
              {health.value ? (
                <div class="settings-grid">
                  <div class="setting-item"><span class="muted small">服务</span><StatusChip status={health.value.status === 'ok' ? 'active' : 'warning'} label={health.value.status} /></div>
                  <div class="setting-item"><span class="muted small">Penpot</span><StatusChip status={health.value.penpot_configured ? 'active' : 'warning'} label={health.value.penpot_configured ? '已配置' : '未配置'} /></div>
                  <div class="setting-item"><span class="muted small">交付输出</span><StatusChip status={health.value.handoff_configured ? 'active' : 'warning'} label={health.value.handoff_configured ? '已配置' : '未配置'} /></div>
                  <div class="setting-item"><span class="muted small">工具</span><strong>{health.value.tools}</strong></div>
                </div>
              ) : <p class="muted">尚未连接。</p>}
            </section>
          </div>
        </>
      )
    }

    function renderExtraction() {
      return (
        <>
          <PageHeader title="模型与提取" description="用于需求分析（LLM）与竞品截图提取（OCR / 视觉模型）。">
            <v-btn variant="text" prepend-icon="mdi-arrow-left" onClick={() => navigate('/settings')}>返回设置</v-btn>
          </PageHeader>
          <section class="panel panel-pad">
            <div class="panel-head">
              <div><h2>Provider 配置</h2><p class="muted">云端模型需要明确授权；API Key 只保存在系统凭据库，不写入数据库或浏览器。</p></div>
              <v-btn variant="outlined" onClick={() => void loadProvider()} loading={loading.value}>重新读取</v-btn>
            </div>
            {error.value && <v-alert type="error" variant="tonal" class="mb-3">{error.value}</v-alert>}
            {message.value && <v-alert type="success" variant="tonal" class="mb-3">{message.value}</v-alert>}
            <div class="form-grid">
              <v-select v-model={form.mode} label="模式" items={MODES} item-title="title" item-value="value" class="span-2" />
              {form.mode === 'local_command' && (
                <>
                  <v-text-field v-model={form.localCommand} label="可执行文件绝对路径" placeholder="/usr/local/bin/local-ocr-provider" />
                  <v-text-field v-model={form.localArgsText} label="参数（每行一个）" placeholder="--lang&#10;zh-Hans" />
                  <v-alert type="info" variant="tonal" class="span-2">本地命令从 stdin 接收 JSON，向 stdout 返回 ProviderOutput JSON；不会执行 shell。</v-alert>
                </>
              )}
              {form.mode === 'cloud_api' && (
                <>
                  <v-text-field v-model={form.cloudEndpoint} label="OpenAI 兼容 Base URL" placeholder="https://api.example.com/v1" class="span-2" />
                  <v-text-field v-model={form.cloudModel} label="模型名称" placeholder="gpt-4.1-mini / qwen2.5-vl" />
                  <v-text-field v-model={form.cloudPromptVersion} label="Prompt 版本" placeholder="extract-ui-v1" />
                  <v-text-field v-model={form.apiKey} label={form.hasApiKey ? 'API Key（已保存，留空保持不变）' : 'API Key'} type="password" class="span-2" />
                  <v-checkbox v-model={form.externalEnabled} label="确认允许将截图和需求文本发送到上述外部端点" class="span-2" />
                  {form.hasApiKey && <v-checkbox v-model={form.clearApiKey} label="清除已保存的 API Key" class="span-2" />}
                  <v-alert type="warning" variant="tonal" class="span-2">需求分析与截图提取共用此云端模型配置；未配置时不会伪造 AI 结果。</v-alert>
                </>
              )}
              {form.mode === 'agent_delegated' && (
                <v-textarea v-model={form.agentInstructions} label="给外部 Agent 的说明" rows={3} class="span-2" placeholder="识别页面文字、布局、组件与交互说明，返回结构化 JSON。" />
              )}
              {form.mode === 'disabled' && <v-alert type="info" variant="tonal" class="span-2">当前不调用外部模型，仅使用本地元数据与人工填写内容。</v-alert>}
            </div>
            <div class="actions">
              {form.hasApiKey && <v-chip color="success" variant="tonal">API Key 已保存</v-chip>}
              <v-btn color="primary" onClick={() => void saveProvider()} loading={saving.value}>保存配置</v-btn>
            </div>
          </section>
        </>
      )
    }

    return () => (
      <div class="page">
        {sub.value === 'extraction' ? renderExtraction() : sub.value === 'mcp' ? (
          <>
            <PageHeader title="MCP 工具" description="查看工具目录并验证调用参数。">
              <v-btn variant="text" prepend-icon="mdi-arrow-left" onClick={() => navigate('/settings')}>返回设置</v-btn>
            </PageHeader>
            <McpToolsPanel />
          </>
        ) : renderHub()}
      </div>
    )
  },
})
