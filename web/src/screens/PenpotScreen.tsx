import {defineComponent,  onMounted, reactive, ref } from 'vue'
import { callTool, postJson, putJson, getJson, CALLER_SUBJECT } from '../api'
import { dateShort } from '../format'
import { useAppStore } from '../store'
import type { PenpotCapability, PenpotSession, PenpotSettings, PenpotDetectResult } from '../types'
import PageHeader from '../components/PageHeader'
import EmptyState from '../components/EmptyState'
import JsonBlock from '../components/JsonBlock'
import NativeDialog from '../components/NativeDialog'
import StatusChip from '../components/StatusChip'

interface PreviewResult { sha256: string; bytes: number }

export default defineComponent({
  name: 'PenpotScreen',
  setup() {
    const store = useAppStore()
    const sessions = ref<PenpotSession[]>([])
    const selectedSession = ref('')
    const loadingSessions = ref(false)
    const capabilities = ref<PenpotCapability[] | null>(null)
    const penpotVersion = ref('')
    const busy = ref('')
    const result = ref<unknown>(null)

    const inspectForm = reactive({ file_ref: '', page_ref: '', target_ref: '', format: 'png' })
    const changeset = reactive({
      id: '', inputText: '', approveDialog: false, approveConfirmed: false,
    })
    const pagesResult = ref<unknown>(null)
    const designSystem = ref<unknown>(null)
    const preview = ref<PreviewResult | null>(null)
  const settings = reactive({ baseUrl: '', sessionId: '', fileRef: '', projectRef: '', pageName: '', bridgeArgvText: '', timeoutMs: 5000 })
  const settingsMeta = reactive({ configured: false, updatedAt: '', hasEnv: false, detectedVersion: '' })
  const detectChecked = ref<string[]>([])

  async function loadSettings() {
    try {
      const data = await getJson<PenpotSettings>('/api/v1/penpot/settings')
      settings.baseUrl = data.baseUrl || ''
      settings.sessionId = data.sessionId || ''
      settings.fileRef = data.fileRef || ''
      settings.projectRef = data.projectRef || ''
      settings.pageName = data.pageName || ''
      settings.bridgeArgvText = (data.bridgeArgv || []).join('\n')
      settings.timeoutMs = data.timeoutMs || 5000
      settingsMeta.configured = data.configured
      settingsMeta.updatedAt = data.updatedAt || ''
      settingsMeta.hasEnv = Boolean(data.hasEnvOverride)
    } catch (err) {
      store.notify(store.errorMessage(err), 'error')
    }
  }

  async function detectPenpot() {
    busy.value = 'detect'
    try {
      const res = await postJson<PenpotDetectResult>('/api/v1/penpot/detect', { baseUrl: settings.baseUrl.trim() || null })
      detectChecked.value = res.checked || []
      if (res.found) {
        settings.baseUrl = res.base_url
        settingsMeta.detectedVersion = res.version || ''
        store.notify(`已发现 Penpot 服务${res.version ? `（${res.version}）` : ''}，请确认连接信息后保存`, 'success')
      } else {
        store.notify('未发现本地 Penpot 服务，请确认服务已启动或手动填写地址', 'error')
      }
    } catch (err) { store.notify(store.errorMessage(err), 'error') } finally { busy.value = '' }
  }

  async function saveSettings() {
    busy.value = 'settings'
    try {
      await putJson('/api/v1/penpot/settings', {
        baseUrl: settings.baseUrl.trim(),
        sessionId: settings.sessionId.trim(),
        fileRef: settings.fileRef.trim(),
        projectRef: settings.projectRef.trim() || null,
        pageName: settings.pageName.trim() || null,
        bridgeArgv: settings.bridgeArgvText.split('\n').map((l) => l.trim()).filter(Boolean),
        timeoutMs: Number(settings.timeoutMs) || 5000,
      })
      store.notify('Penpot 连接配置已保存', 'success')
      await loadSettings()
      await store.refreshHealth()
      await loadSessions()
    } catch (err) { store.notify(store.errorMessage(err), 'error') } finally { busy.value = '' }
  }

    async function loadSessions() {
      loadingSessions.value = true
      try {
        const res = await callTool<{ sessions: PenpotSession[] }>('dp_list_sessions')
        sessions.value = res.sessions
        if (!selectedSession.value && res.sessions.length > 0) {
          selectedSession.value = res.sessions[0].session_ref
          inspectForm.file_ref = res.sessions[0].file_ref
          await selectSession()
        }
      } catch (err) {
        store.notify(store.errorMessage(err), 'error')
      } finally {
        loadingSessions.value = false
      }
    }

    async function selectSession() {
      if (!selectedSession.value) return
      try {
        await callTool('dp_select_session', { session_ref: selectedSession.value })
        const session = sessions.value.find((s) => s.session_ref === selectedSession.value)
        if (session) inspectForm.file_ref = session.file_ref
        await loadCapabilities()
      } catch (err) {
        store.notify(store.errorMessage(err), 'error')
      }
    }

    async function loadCapabilities() {
      if (!selectedSession.value) return
      busy.value = 'capabilities'
      try {
        const res = await callTool<{ penpot_version: string; capabilities: PenpotCapability[] }>('dp_get_capabilities', {
          session_ref: selectedSession.value,
        })
        capabilities.value = res.capabilities
        penpotVersion.value = res.penpot_version
      } catch (err) {
        store.notify(store.errorMessage(err), 'error')
      } finally {
        busy.value = ''
      }
    }

    async function run(action: string, threshold: () => Promise<void>) {
      busy.value = action
      try { await threshold() } catch (err) { store.notify(store.errorMessage(err), 'error') } finally { busy.value = '' }
    }

    const inspectPage = () => run('inspect', async () => {
      result.value = await callTool('dp_inspect_page', {
        session_ref: selectedSession.value,
        page_ref: inspectForm.page_ref.trim(),
      })
    })
    const inspectFile = () => run('file', async () => {
      result.value = await callTool('dp_inspect_file', {
        session_ref: selectedSession.value,
        file_ref: inspectForm.file_ref.trim() || null,
      })
    })
    const getDesignSystem = () => run('ds', async () => {
      designSystem.value = await callTool('dp_get_design_system', {
        session_ref: selectedSession.value,
        page_ref: inspectForm.page_ref.trim() || null,
      })
    })
    const exportPreview = () => run('preview', async () => {
      if (!inspectForm.target_ref.trim()) throw new Error('请填写预览目标引用（节点或页面引用）')
      const res = await callTool<PreviewResult>('dp_export_preview', {
        session_ref: selectedSession.value,
        target_ref: inspectForm.target_ref.trim(),
        format: inspectForm.format,
      })
      preview.value = res
      store.notify(`预览已导出：${res.sha256.slice(0, 12)}…（${res.bytes} 字节）`, 'success')
    })

    async function loadExample() {
      try {
        const example = await fetch('/design-ir-minimal.example.json').then((r) => r.json())
        const pid = store.state.projects[0]?.id ?? ''
        if (example && typeof example === 'object') example.project_id = pid
        changeset.inputText = JSON.stringify({ project_id: pid, design_ir: example }, null, 2)
      } catch {
        store.notify('无法加载示例 Design IR', 'error')
      }
    }

    const createChangeset = () => run('create', async () => {
      if (!changeset.inputText.trim()) throw new Error('请填写 ChangeSet 输入（包含 project_id 与 design_ir）')
      const input = JSON.parse(changeset.inputText)
      const res = await callTool<{ change_set?: { id?: string }; id?: string }>('dp_create_changeset', {
        input,
        idempotency_key: changeset.id.trim() || null,
      })
      result.value = res
      changeset.id = res.change_set?.id ?? res.id ?? changeset.id
      store.notify('ChangeSet 已创建', 'success')
    })
    const getChangeset = () => run('get', async () => {
      if (!changeset.id.trim()) throw new Error('请填写 ChangeSet ID')
      result.value = await callTool('dp_get_changeset', { changeset_id: changeset.id.trim() })
    })
    const approveChangeset = () => {
      changeset.approveConfirmed = false
      changeset.approveDialog = true
    }
    const confirmApprove = () => run('approve', async () => {
      if (!changeset.approveConfirmed) throw new Error('请勾选确认后再批准')
      result.value = await callTool('dp_approve_changeset', {
        changeset_id: changeset.id.trim(),
        approval_context: { approver: CALLER_SUBJECT, confirmed: true },
      })
      changeset.approveDialog = false
      store.notify('ChangeSet 已人工批准', 'success')
    })
    const applyChangeset = () => run('apply', async () => {
      result.value = await callTool('dp_apply_changeset', { changeset_id: changeset.id.trim() })
      store.notify('ChangeSet 应用完成', 'success')
    })
    const verifyChangeset = () => run('verify', async () => {
      result.value = await callTool('dp_verify_changeset', { changeset_id: changeset.id.trim() })
      store.notify('ChangeSet 校验完成', 'success')
    })

    onMounted(() => {
      if (!store.state.projects.length) void store.refreshProjects()
      void loadSettings()
      void loadSessions()
      void loadExample()
    })

    return () => (
      <div class="page">
        <PageHeader
          eyebrow="设计"
          title="Penpot 集成"
          description="选择显式会话，检查文件与设计系统，并通过受控的 ChangeSet 流程完成批准、应用与读回验证。"
        >
          <v-btn variant="tonal" prepend-icon="mdi-refresh" onClick={() => void loadSessions()} loading={loadingSessions.value}>刷新会话</v-btn>
        </PageHeader>

        <section class="panel panel-pad">
          <div class="panel-head">
            <div>
              <h2>连接配置</h2>
              <p class="muted">配置 Penpot 服务地址与会话。可自动探测本机 Penpot；页面不保存或显示访问令牌。</p>
            </div>
            <span class="meta">{settingsMeta.configured ? '连接已配置' : '尚未配置'}{settingsMeta.hasEnv ? ' · 正在使用环境变量配置' : ''}</span>
          </div>
          <div class="form-grid">
            <v-text-field v-model={settings.baseUrl} label="Penpot 服务地址" placeholder="http://localhost:9001" />
            <v-text-field v-model={settings.sessionId} label="会话 ID" placeholder="默认 default，可稍后修改" />
            <v-text-field v-model={settings.fileRef} label="当前文件引用" placeholder="默认 current，可稍后修改" />
            <v-text-field v-model={settings.projectRef} label="项目引用（可选，可留空）" placeholder="project-..." />
            <v-text-field v-model={settings.pageName} label="默认页面名（可选）" placeholder="页面名" />
            <v-text-field v-model={settings.timeoutMs} label="超时（毫秒）" type="number" />
            <v-textarea v-model={settings.bridgeArgvText} label="Bridge 命令（每行一个参数，留空使用内置桥接脚本）" rows={2} class="span-2" placeholder="留空使用内置 live_bridge.py" />
          </div>
          <div class="actions">
            <v-btn variant="outlined" prepend-icon="mdi-radar" onClick={() => void detectPenpot()} loading={busy.value === 'detect'}>自动探测 Penpot</v-btn>
            <v-btn variant="outlined" prepend-icon="mdi-refresh" onClick={() => void loadSessions()} loading={loadingSessions.value}>刷新会话</v-btn>
            <v-btn color="primary" onClick={() => void saveSettings()} loading={busy.value === 'settings'}>保存并连接</v-btn>
          </div>
          {settingsMeta.detectedVersion && <p class="muted small">已探测到 Penpot {settingsMeta.detectedVersion}{detectChecked.value.length ? ` · 检查地址：${detectChecked.value.join('、')}` : ''}</p>}
        </section>

        <section class="panel">
          <div class="panel-head">
            <div>
              <h2>会话</h2>
              <p class="muted">凭据只保存在本机安全存储中，页面不显示任何令牌。</p>
            </div>
            {penpotVersion.value && <span class="meta">Penpot {penpotVersion.value}</span>}
          </div>
          {sessions.value.length === 0 ? (
            <EmptyState
              icon="mdi-connection"
              title="没有可用的 Penpot 会话"
              description="请先在服务端配置 Penpot 会话与连接，然后刷新会话列表。"
            />
          ) : (
            <div class="row gap wrap">
              {sessions.value.map((session) => (
                <button
                  type="button"
                  key={session.session_ref}
                  class={['select-card', selectedSession.value === session.session_ref ? 'is-selected' : '']}
                  onClick={() => { selectedSession.value = session.session_ref; void selectSession() }}
                >
                  <div class="row-between">
                    <strong>{session.file_ref}</strong>
                    <StatusChip status={session.available ? 'active' : 'failed'} label={session.available ? '可用' : '不可用'} />
                  </div>
                  <span class="mono muted small">{session.session_ref}</span>
                </button>
              ))}
            </div>
          )}
        </section>

        {capabilities.value && (
          <section class="panel">
            <div class="panel-head">
              <div>
                <h2>能力矩阵</h2>
                <p class="muted">仅展示与当前 Penpot 版本匹配且已验证的能力状态。</p>
              </div>
              <v-btn variant="text" onClick={() => void loadCapabilities()} loading={busy.value === 'capabilities'}>刷新能力</v-btn>
            </div>
            <div class="capability-grid">
              {capabilities.value.map((cap) => (
                <article class="capability-card" key={cap.name}>
                  <div class="row-between">
                    <strong>{cap.name}</strong>
                    <StatusChip status={cap.status} />
                  </div>
                  <div class="meta-grid">
                    <span>工具：{cap.tool}</span>
                    <span>验证版本：{cap.verified_version}</span>
                  </div>
                  {cap.degradation && <p class="muted small">{cap.degradation}</p>}
                </article>
              ))}
            </div>
          </section>
        )}

        {selectedSession.value && (
          <>
            <div class="two-column">
              <section class="panel">
                <h2>检查与预览</h2>
                <div class="form-stack">
                  <v-text-field v-model={inspectForm.file_ref} label="文件引用" />
                  <v-text-field v-model={inspectForm.page_ref} label="页面引用" placeholder="例如：page-inspect-1" />
                  <div class="actions">
                    <v-btn variant="outlined" onClick={() => void inspectFile()} loading={busy.value === 'file'}>读取文件</v-btn>
                    <v-btn variant="outlined" onClick={() => void inspectPage()} loading={busy.value === 'inspect'}>读取页面</v-btn>
                    <v-btn variant="outlined" onClick={() => void getDesignSystem()} loading={busy.value === 'ds'}>设计系统</v-btn>
                  </div>
                  <v-divider />
                  <v-text-field v-model={inspectForm.target_ref} label="预览目标引用" placeholder="节点或页面引用" />
                  <div class="row gap">
                    <v-select v-model={inspectForm.format} label="格式" items={['png']} class="grow" />
                    <v-btn color="primary" onClick={() => void exportPreview()} loading={busy.value === 'preview'}>导出预览</v-btn>
                  </div>
                  {preview.value && (
                    <div class="meta-grid">
                      <span>SHA-256：<span class="mono">{preview.value.sha256}</span></span>
                      <span>大小：{preview.value.bytes} 字节</span>
                    </div>
                  )}
                </div>
                {result.value && (
                  <div class="result-panel">
                    <div class="field-label">最近结果</div>
                    <JsonBlock value={result.value} />
                  </div>
                )}
              </section>

              <section class="panel">
                <div class="panel-head">
                  <div>
                    <h2>设计系统</h2>
                    <p class="muted">来自指定页面的颜色、字体与圆角等令牌。</p>
                  </div>
                </div>
                {designSystem.value ? <JsonBlock value={designSystem.value} /> : (
                  <EmptyState title="尚未读取" description="点击“设计系统”从当前会话读取令牌。" icon="mdi-palette-outline" />
                )}
              </section>
            </div>

            <section class="panel">
              <div class="panel-head">
                <div>
                  <h2>受控 ChangeSet</h2>
                  <p class="muted">依次创建草稿、人工批准、应用并读回验证。应用前请核对操作范围与权限。</p>
                </div>
              </div>
              <div class="form-grid">
                <v-text-field v-model={changeset.id} label="ChangeSet ID / 幂等键" placeholder="chg-..." />
              </div>
              <div class="row gap wrap mb-3">
                <v-btn variant="outlined" onClick={() => void loadExample()}>载入示例输入</v-btn>
                <v-btn color="primary" onClick={() => void createChangeset()} loading={busy.value === 'create'}>创建草稿</v-btn>
                <v-btn variant="outlined" onClick={() => void getChangeset()} loading={busy.value === 'get'}>读取</v-btn>
                <v-btn variant="outlined" color="success" onClick={approveChangeset}>人工批准</v-btn>
                <v-btn variant="outlined" color="warning" onClick={() => void applyChangeset()} loading={busy.value === 'apply'}>应用</v-btn>
                <v-btn variant="outlined" onClick={() => void verifyChangeset()} loading={busy.value === 'verify'}>读回验证</v-btn>
              </div>
              <label class="field-label" for="changeset-input">ChangeSet 输入（JSON：project_id + design_ir）</label>
              <v-textarea
                id="changeset-input"
                v-model={changeset.inputText}
                rows={16}
                class="mono-input"
                spellcheck={false}
              />
              <div class="result-panel">
                <div class="field-label">ChangeSet 状态与报告</div>
                {result.value ? <JsonBlock value={result.value} /> : <p class="muted">尚未创建或读取 ChangeSet。</p>}
              </div>
            </section>
          </>
        )}

        <NativeDialog open={changeset.approveDialog} title="人工批准 ChangeSet" onClose={() => (changeset.approveDialog = false)}>
          <div class="form-stack">
            <v-alert type="warning" variant="tonal">
              批准将绑定到当前 ChangeSet 内容哈希。应用前请确认操作列表、目标页面与权限均符合预期。
            </v-alert>
            <p class="muted">批准人：<span class="mono">{CALLER_SUBJECT}</span> · ChangeSet：<span class="mono">{changeset.id || '—'}</span></p>
            <label class="checkbox-row">
              <input
                type="checkbox"
                checked={changeset.approveConfirmed}
                onChange={(e: Event) => (changeset.approveConfirmed = (e.target as HTMLInputElement).checked)}
              />
              <span>我已核对 ChangeSet 内容，并确认以人工身份批准。</span>
            </label>
          </div>
          {{
            actions: () => (
              <>
                <v-btn variant="text" onClick={() => (changeset.approveDialog = false)}>取消</v-btn>
                <v-btn color="success" onClick={() => void confirmApprove()} disabled={!changeset.approveConfirmed || !changeset.id.trim()} loading={busy.value === 'approve'}>确认批准</v-btn>
              </>
            ),
          }}
        </NativeDialog>
      </div>
    )
  },
})
