import {defineComponent,  computed, onMounted, reactive, ref } from 'vue'
import { callTool } from '../api'
import { useAppStore } from '../store'
import PageHeader from '../components/PageHeader'
import JsonBlock from '../components/JsonBlock'
import EmptyState from '../components/EmptyState'

const sampleManifest = {
  import_mode: 'copy',
  files: [
    {
      path: 'references/example.png',
      sha256: 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855',
      size_bytes: 0,
      rights: 'user_owned',
      can_display: true,
      can_analyze_transiently: true,
      can_store_metadata: true,
      can_persist_binary: true,
      can_cache: false,
      can_index_text: true,
      can_store_derived_summary: true,
      can_embed: false,
      can_export: true,
      requires_attribution: false,
      retention_ttl_seconds: 0,
      evidence: 'ev-user-import-1',
    },
  ],
}

export default defineComponent({
  name: 'ImportScreen',
  props: { embedded: { type: Boolean, default: false } },
  setup(props) {
    const store = useAppStore()
    const projectId = ref('')
    const manifestText = ref(JSON.stringify(sampleManifest, null, 2))
    const idempotencyKey = ref(`web-import-${Date.now()}`)
    const saving = ref(false)
    const result = ref<unknown>(null)
    const error = ref('')

    const projects = computed(() => store.state.projects)
    onMounted(() => { if (!store.state.projects.length) void store.refreshProjects() })

    async function submit() {
      error.value = ''
      if (!projectId.value) { error.value = '请选择项目'; return }
      saving.value = true
      try {
        const manifest = JSON.parse(manifestText.value)
        result.value = await callTool('di_import_user_assets', {
          project_id: projectId.value,
          manifest,
          idempotency_key: idempotencyKey.value.trim() || `web-import-${Date.now()}`,
        })
        store.notify('导入声明已提交', 'success')
      } catch (err) {
        error.value = store.errorMessage(err)
      } finally {
        saving.value = false
      }
    }

    return () => (
      <div class="page">
        {!props.embedded && <PageHeader
          eyebrow="资料"
          title="导入资产"
          description="通过显式清单声明用户选择的文件、来源权利与允许的处理范围。系统不会猜测权限或静默扩大授权。"
        />}
        <div class="two-column">
          <section class="panel">
            <div class="panel-head">
              <div>
                <h2>导入声明</h2>
                <p class="muted">选择项目并提交 JSON 清单。SHA-256、大小与权限标记必须与真实文件一致。</p>
              </div>
            </div>
            <div class="form-stack">
              <v-select
                v-model={projectId.value}
                label="目标项目"
                items={projects.value.map((p) => ({ title: p.name, value: p.id }))}
                no-data-text="还没有项目，请先创建项目"
              />
              <v-text-field v-model={idempotencyKey.value} label="幂等键" />
              <v-textarea v-model={manifestText.value} label="导入清单（JSON）" rows={18} class="mono-input" spellcheck={false} />
              {error.value && <v-alert type="error" variant="tonal">{error.value}</v-alert>}
              <div class="actions">
                <v-btn color="primary" onClick={submit} loading={saving.value}>提交导入声明</v-btn>
              </div>
            </div>
          </section>
          <section class="panel">
            <h2>返回结果</h2>
            {result.value ? <JsonBlock value={result.value} /> : (
              <EmptyState title="尚未提交" description="提交成功后将在这里显示导入批次号、状态与处理进度。" icon="mdi-tray-arrow-down" />
            )}
            <div class="hint-box">
              <div class="field-label">权限标记说明</div>
              <ul class="hint-list">
                <li><strong>user_owned</strong>：用户自有或已获完整授权的资料。</li>
                <li><strong>open_licensed</strong>：开放许可资料，需保留署名等要求。</li>
                <li><strong>authorized_external</strong>：已获明确授权的外部资料。</li>
                <li><strong>transient_external</strong>：仅允许临时分析，不应长期保留正文或二进制。</li>
              </ul>
            </div>
          </section>
        </div>
      </div>
    )
  },
})
