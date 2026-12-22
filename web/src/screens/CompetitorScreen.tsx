import { computed, defineComponent, onMounted, reactive, ref } from 'vue'
import { postJson } from '../api'
import { useAppStore } from '../store'
import { navigate } from '../router'
import type { CompetitorExtractionResult } from '../types'
import PageHeader from '../components/PageHeader'
import EmptyState from '../components/EmptyState'
import StatusChip from '../components/StatusChip'
import { percent } from '../format'

const MAX_FILES = 24
const MAX_BYTES = 12 * 1024 * 1024
const ACCEPTED = ['image/png', 'image/jpeg', 'image/gif']

const rightsOptions = [
  { title: '已获明确授权的外部资料（authorized_external）', value: 'authorized_external' },
  { title: '用户自有或拥有完整权利（user_owned）', value: 'user_owned' },
  { title: '开放许可资料（open_licensed）', value: 'open_licensed' },
]

const screenTypes = [
  { title: '页面 Screen', value: 'screen' },
  { title: '弹窗 / 对话框 Modal', value: 'modal' },
  { title: '流程 Flow', value: 'flow' },
  { title: '状态 State', value: 'state' },
  { title: '组件 Component', value: 'component' },
  { title: '引导 Onboarding', value: 'onboarding' },
]

interface ShotDraft {
  id: string
  filename: string
  dataUrl: string
  mime: string
  size: number
  width: number
  height: number
  title: string
  screenType: string
  description: string
  extractedText: string
  layoutSummary: string
  tagsText: string
  palette: string[]
  avgLuminance: number
  contrast: number
  orientation: string
}

let shotSeq = 0

function cleanTitle(filename: string): string {
  const base = filename.replace(/\.[^.]+$/, '').replace(/[_-]+/g, ' ').trim()
  return base ? base.slice(0, 48) : '未命名界面'
}

function loadImage(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image()
    img.onload = () => resolve(img)
    img.onerror = () => reject(new Error('图片预览加载失败'))
    img.src = src
  })
}

function hex(r: number, g: number, b: number): string {
  return `#${[r, g, b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('').toUpperCase()}`
}

async function analyzeImage(dataUrl: string) {
  const img = await loadImage(dataUrl)
  const width = img.naturalWidth || img.width
  const height = img.naturalHeight || img.height
  const canvas = document.createElement('canvas')
  const scale = Math.min(1, 120 / Math.max(width, height, 1))
  canvas.width = Math.max(1, Math.round(width * scale))
  canvas.height = Math.max(1, Math.round(height * scale))
  const ctx = canvas.getContext('2d', { willReadFrequently: true })
  if (!ctx) throw new Error('浏览器不支持画布分析')
  ctx.drawImage(img, 0, 0, canvas.width, canvas.height)
  const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data
  const buckets = new Map<number, { count: number; r: number; g: number; b: number }>()
  let lumaSum = 0
  let lumaMin = 1
  let lumaMax = 0
  let samples = 0
  for (let i = 0; i < data.length; i += 16) {
    const r = data[i]
    const g = data[i + 1]
    const b = data[i + 2]
    const a = data[i + 3]
    if (a < 24) continue
    const luma = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255
    lumaSum += luma
    lumaMin = Math.min(lumaMin, luma)
    lumaMax = Math.max(lumaMax, luma)
    samples += 1
    const key = ((r >> 4) << 8) | ((g >> 4) << 4) | (b >> 4)
    const bucket = buckets.get(key) ?? { count: 0, r: 0, g: 0, b: 0 }
    bucket.count += 1
    bucket.r += r
    bucket.g += g
    bucket.b += b
    buckets.set(key, bucket)
  }
  const palette = [...buckets.values()]
    .sort((a, b) => b.count - a.count)
    .slice(0, 6)
    .map((bucket) => hex(bucket.r / bucket.count, bucket.g / bucket.count, bucket.b / bucket.count))
  const avgLuminance = samples ? lumaSum / samples : 0
  const contrast = samples ? lumaMax - lumaMin : 0
  return {
    width,
    height,
    orientation: width >= height ? 'landscape' : 'portrait',
    palette,
    avgLuminance,
    contrast,
  }
}

function readAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result))
    reader.onerror = () => reject(new Error('读取截图失败'))
    reader.readAsDataURL(file)
  })
}

export default defineComponent({
  name: 'CompetitorScreen',
  props: { embedded: { type: Boolean, default: false } },
  setup(props) {
    const store = useAppStore()
    const fileInput = ref<HTMLInputElement | null>(null)
    const dragOver = ref(false)
    const analyzing = ref(false)
    const submitting = ref(false)
    const error = ref('')
    const result = ref<CompetitorExtractionResult | null>(null)
    const shots = ref<ShotDraft[]>([])

    const form = reactive({
      projectId: '',
      appName: '',
      publisher: '',
      category: '',
      platforms: [] as string[],
      sourceUrl: '',
      rightsBasis: 'authorized_external',
      rightsDeclaration: '',
    })

    const projects = computed(() => store.state.projects)
    const busy = computed(() => analyzing.value || submitting.value)
    const totalBytes = computed(() => shots.value.reduce((sum, shot) => sum + shot.size, 0))
    const canSubmit = computed(() =>
      Boolean(form.projectId && form.appName.trim() && form.rightsDeclaration.trim() && shots.value.length) && !busy.value,
    )
    const checklist = computed(() => [
      { label: '选择所属项目', done: Boolean(form.projectId), hint: '提取结果归入该项目的资料与证据体系' },
      { label: '填写竞品应用名称', done: Boolean(form.appName.trim()), hint: '应用档案会自动写入资料库（类型：app）' },
      { label: '上传至少一张界面截图', done: shots.value.length > 0, hint: '支持 PNG / JPEG / GIF，每张不超过 12 MB' },
      { label: '确认权利依据与声明', done: Boolean(form.rightsDeclaration.trim()), hint: '权利声明将与每个资产和证据一同保存' },
    ])

    onMounted(() => { if (!store.state.projects.length) void store.refreshProjects() })

    function resetDraft() {
      result.value = null
      error.value = ''
      shots.value = []
      form.appName = ''
      form.publisher = ''
      form.category = ''
      form.platforms = []
      form.sourceUrl = ''
      form.rightsDeclaration = ''
    }

    function resetAll() {
      resetDraft()
      if (fileInput.value) fileInput.value.value = ''
    }

    async function addFiles(fileList: File[] | FileList) {
      error.value = ''
      const files = Array.from(fileList)
      const remaining = MAX_FILES - shots.value.length
      if (remaining <= 0) {
        store.notify(`一次最多提取 ${MAX_FILES} 张截图`, 'error')
        return
      }
      if (files.length > remaining) {
        store.notify(`已截取前 ${remaining} 张，单次最多 ${MAX_FILES} 张`, 'info')
      }
      analyzing.value = true
      try {
        for (const file of files.slice(0, remaining)) {
          const lower = file.name.toLowerCase()
          const validExt = /\.(png|jpe?g|gif)$/.test(lower)
          if (!ACCEPTED.includes(file.type) && !validExt) {
            store.notify(`${file.name} 不是 PNG / JPEG / GIF 图片`, 'error')
            continue
          }
          if (file.size > MAX_BYTES) {
            store.notify(`${file.name} 超过 12 MB，已跳过`, 'error')
            continue
          }
          const dataUrl = await readAsDataUrl(file)
          const analysis = await analyzeImage(dataUrl)
          const draft: ShotDraft = {
            id: `shot-${++shotSeq}`,
            filename: file.name,
            dataUrl,
            mime: file.type || `image/${lower.split('.').pop()?.replace('jpg', 'jpeg')}`,
            size: file.size,
            width: analysis.width,
            height: analysis.height,
            title: cleanTitle(file.name),
            screenType: 'screen',
            description: '',
            extractedText: '',
            layoutSummary: `${analysis.orientation === 'landscape' ? '横向' : '纵向'}界面，${analysis.width}×${analysis.height}，主色调 ${analysis.palette.slice(0, 3).join(' / ') || '待分析'}`,
            tagsText: '',
            palette: analysis.palette,
            avgLuminance: analysis.avgLuminance,
            contrast: analysis.contrast,
            orientation: analysis.orientation,
          }
          shots.value.push(draft)
        }
      } catch (err) {
        store.notify(store.errorMessage(err), 'error')
      } finally {
        analyzing.value = false
        if (fileInput.value) fileInput.value.value = ''
      }
    }

    function onFileChange(event: Event) {
      const input = event.target as HTMLInputElement
      if (input.files?.length) void addFiles(input.files)
    }

    function onDrop(event: DragEvent) {
      event.preventDefault()
      dragOver.value = false
      if (event.dataTransfer?.files?.length) void addFiles(event.dataTransfer.files)
    }

    function removeShot(index: number) {
      shots.value.splice(index, 1)
    }

    function moveShot(index: number, direction: -1 | 1) {
      const target = index + direction
      if (target < 0 || target >= shots.value.length) return
      const copy = shots.value.slice()
      const [item] = copy.splice(index, 1)
      copy.splice(target, 0, item)
      shots.value = copy
    }

    function parseTags(value: string): string[] {
      return value.split(/[,，\n]/).map((tag) => tag.trim()).filter(Boolean)
    }

    async function submit() {
      error.value = ''
      if (!form.projectId) { error.value = '请选择所属项目'; return }
      if (!form.appName.trim()) { error.value = '请填写竞品应用名称'; return }
      if (!form.rightsDeclaration.trim()) { error.value = '请填写权利依据与使用声明'; return }
      if (!shots.value.length) { error.value = '请至少上传一张界面截图'; return }
      submitting.value = true
      try {
        const payload = {
          project_id: form.projectId,
          app: {
            name: form.appName.trim(),
            publisher: form.publisher.trim(),
            category: form.category.trim(),
            platforms: form.platforms,
            source_url: form.sourceUrl.trim(),
          },
          rights_basis: form.rightsBasis,
          rights_declaration: form.rightsDeclaration.trim(),
          screenshots: shots.value.map((shot) => ({
            filename: shot.filename,
            data_url: shot.dataUrl,
            title: shot.title.trim() || cleanTitle(shot.filename),
            screen_type: shot.screenType,
            description: shot.description.trim(),
            extracted_text: shot.extractedText.trim(),
            layout_summary: shot.layoutSummary.trim(),
            tags: parseTags(shot.tagsText),
            visual: {
              palette: shot.palette,
              avg_luminance: Number(shot.avgLuminance.toFixed(4)),
              contrast: Number(shot.contrast.toFixed(4)),
              orientation: shot.orientation,
            },
          })),
        }
        result.value = await postJson<CompetitorExtractionResult>('/api/v1/competitors/extract', payload)
        store.notify(`已提取并入库 ${result.value.extracted_count} 张截图`, 'success')
      } catch (err) {
        error.value = store.errorMessage(err)
        store.notify(error.value, 'error')
      } finally {
        submitting.value = false
      }
    }

    function openLibrary(entityType: string, entityId: string) {
      navigate('library', { entity_type: entityType, entity_id: entityId })
    }

    function formatBytes(bytes: number): string {
      if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`
      return `${(bytes / 1024 / 1024).toFixed(1)} MB`
    }

    return () => (
      <div class="page">
        {!props.embedded && <PageHeader
          eyebrow="资料 · 竞品研究"
          title="竞品截图提取"
          description="上传已知竞品 App 的界面截图，自动分析尺寸、方向与主色调，补全结构化信息后连同权利声明一并入库，形成可检索、可追溯的应用与界面档案。"
        />}

        <div class="competitor-layout">
          <div class="competitor-main">
            <section class="panel">
              <div class="panel-head">
                <div>
                  <h2>1 · 选择项目与应用</h2>
                  <p class="muted">确定提取归属，并为竞品建立独立的应用档案。</p>
                </div>
              </div>
              <div class="form-grid two">
                <v-select
                  v-model={form.projectId}
                  label="所属项目 *"
                  items={projects.value.map((p) => ({ title: p.name, value: p.id }))}
                  no-data-text="还没有项目，请先创建项目"
                  prepend-inner-icon="mdi-folder-outline"
                />
                <v-text-field
                  v-model={form.appName}
                  label="竞品应用名称 *"
                  placeholder="例如：Notion、Airbnb"
                  prepend-inner-icon="mdi-cellphone"
                />
                <v-text-field v-model={form.publisher} label="开发 / 发布者" placeholder="例如：Notion Labs" />
                <v-text-field v-model={form.category} label="产品分类" placeholder="例如：效率、旅行、社交" />
                <v-select
                  v-model={form.platforms}
                  label="目标平台"
                  multiple
                  chips
                  items={['iOS', 'Android', 'Web', 'macOS', 'Windows', 'HarmonyOS']}
                />
                <v-text-field
                  v-model={form.sourceUrl}
                  label="来源链接"
                  placeholder="App Store / 官网 / 参考页面"
                  prepend-inner-icon="mdi-link-variant"
                />
              </div>
            </section>

            <section class="panel">
              <div class="panel-head">
                <div>
                  <h2>2 · 上传界面截图</h2>
                  <p class="muted">支持拖拽或选择多张 PNG / JPEG / GIF。系统会在浏览器本地提取尺寸、方向与主色，不上传图片内容到第三方。</p>
                </div>
                <div class="panel-meta">{shots.value.length} / {MAX_FILES} 张</div>
              </div>

              <div
                class={['dropzone', dragOver.value ? 'is-over' : '']}
                onDragover={(e: DragEvent) => { e.preventDefault(); dragOver.value = true }}
                onDragleave={() => { dragOver.value = false }}
                onDrop={onDrop}
              >
                <input
                  ref={fileInput}
                  class="sr-only"
                  type="file"
                  accept="image/png,image/jpeg,image/gif"
                  multiple
                  onChange={onFileChange}
                />
                <div class="dropzone-icon"><v-icon icon="mdi-image-plus-outline" size="36" /></div>
                <div class="dropzone-copy">
                  <strong>拖拽截图到这里，或点击选择文件</strong>
                  <span>每张不超过 12 MB · 最多 {MAX_FILES} 张 · 保留原始像素用于入库与导出</span>
                </div>
                <v-btn color="primary" variant="tonal" onClick={() => fileInput.value?.click()} loading={analyzing.value}>
                  选择截图
                </v-btn>
              </div>

              {shots.value.length === 0 ? (
                <EmptyState
                  icon="mdi-image-multiple-outline"
                  title="还没有截图"
                  description="上传竞品 App 的登录、首页、列表、详情或关键流程截图，系统会为每张图生成可编辑的结构化草稿。"
                />
              ) : (
                <div class="shot-list">
                  {shots.value.map((shot, index) => (
                    <article class="shot-card" key={shot.id}>
                      <div class="shot-preview">
                        <img src={shot.dataUrl} alt={`${shot.filename} 预览`} />
                        <div class="shot-order">#{index + 1}</div>
                      </div>
                      <div class="shot-body">
                        <div class="shot-head">
                          <div class="shot-file">
                            <strong>{shot.filename}</strong>
                            <span>{shot.width}×{shot.height} · {formatBytes(shot.size)} · {shot.orientation === 'landscape' ? '横向' : '纵向'}</span>
                          </div>
                          <div class="shot-actions">
                            <button type="button" class="icon-button small" title="前移" disabled={index === 0} onClick={() => moveShot(index, -1)}>
                              <v-icon icon="mdi-arrow-up" size="16" />
                            </button>
                            <button type="button" class="icon-button small" title="后移" disabled={index === shots.value.length - 1} onClick={() => moveShot(index, 1)}>
                              <v-icon icon="mdi-arrow-down" size="16" />
                            </button>
                            <button type="button" class="icon-button small danger" title="移除" onClick={() => removeShot(index)}>
                              <v-icon icon="mdi-trash-can-outline" size="16" />
                            </button>
                          </div>
                        </div>

                        <div class="palette-row">
                          {shot.palette.map((color) => (
                            <span class="swatch" key={color} title={color} style={{ backgroundColor: color }} />
                          ))}
                          <span class="palette-note">主色 · 平均亮度 {percent(shot.avgLuminance)} · 对比 {percent(shot.contrast)}</span>
                        </div>

                        <div class="form-grid two">
                          <v-text-field v-model={shot.title} label="界面标题" density="compact" />
                          <v-select v-model={shot.screenType} label="界面类型" items={screenTypes} density="compact" />
                        </div>
                        <v-textarea
                          v-model={shot.extractedText}
                          label="界面文字（OCR / 手动补全）"
                          placeholder="每行或短语填写截图中的关键文字，例如：手机号 验证码 登录 注册"
                          rows={2}
                          auto-grow
                        />
                        <v-textarea
                          v-model={shot.description}
                          label="界面说明"
                          placeholder="这个界面的目标、关键信息与交互是什么？"
                          rows={2}
                          auto-grow
                        />
                        <v-textarea
                          v-model={shot.layoutSummary}
                          label="布局摘要"
                          rows={2}
                          auto-grow
                        />
                        <v-text-field
                          v-model={shot.tagsText}
                          label="标签（逗号分隔）"
                          placeholder="登录, 验证码, 表单"
                          density="compact"
                        />
                      </div>
                    </article>
                  ))}
                </div>
              )}
            </section>

            <section class="panel">
              <div class="panel-head">
                <div>
                  <h2>3 · 权利依据与入库确认</h2>
                  <p class="muted">系统默认拒绝未知权利来源；权利声明会随资产、证据与资料库文档一起保存，用于后续审计和导出。</p>
                </div>
              </div>
              <div class="form-stack">
                <v-select
                  v-model={form.rightsBasis}
                  label="权利依据 *"
                  items={rightsOptions}
                  prepend-inner-icon="mdi-shield-check-outline"
                />
                <v-textarea
                  v-model={form.rightsDeclaration}
                  label="权利声明 *"
                  placeholder="请说明你拥有该截图的使用权、授权来源或开放许可依据，例如：用户确认拥有使用该截图进行研究、分析与入库的授权。"
                  rows={3}
                  auto-grow
                />
                {error.value && <v-alert type="error" variant="tonal">{error.value}</v-alert>}
                <div class="actions">
                  <v-btn color="primary" size="large" prepend-icon="mdi-database-arrow-up-outline" onClick={submit} loading={submitting.value} disabled={!canSubmit.value}>
                    开始提取并入库
                  </v-btn>
                  <v-btn variant="text" onClick={resetAll} disabled={busy.value}>清空表单</v-btn>
                </div>
              </div>
            </section>

            {result.value && (
              <section class="panel result-panel">
                <div class="result-banner">
                  <div class="result-mark"><v-icon icon="mdi-check-bold" size="22" /></div>
                  <div>
                    <h2>提取完成，已归档入库</h2>
                    <p>应用「{result.value.app.name}」及其 {result.value.extracted_count} 个界面已写入项目资料库，并绑定来源策略与证据。</p>
                  </div>
                  <div class="result-actions">
                    <v-btn color="primary" onClick={() => openLibrary('app', result.value!.app.library_entity_id)}>查看应用档案</v-btn>
                    <v-btn variant="tonal" onClick={resetDraft}>继续录入下一个竞品</v-btn>
                  </div>
                </div>
                <div class="result-meta">
                  <div><span>应用 ID</span><code>{result.value.app.id}</code></div>
                  <div><span>来源 ID</span><code>{result.value.source_id}</code></div>
                  <div><span>策略快照</span><code>{result.value.policy_snapshot_id}</code></div>
                  <div><span>参考记录版本</span><strong>v{result.value.app.reference_version}</strong></div>
                </div>
                <div class="result-grid">
                  {result.value.screens.map((screen, index) => (
                    <article class="result-card" key={screen.screen_id}>
                      <div class="result-card-head">
                        <div>
                          <span class="result-index">界面 {String(index + 1).padStart(2, '0')}</span>
                          <strong>{screen.title}</strong>
                        </div>
                        <StatusChip status="unverified" />
                      </div>
                      <div class="palette-row">
                        {screen.palette.map((color) => (
                          <span class="swatch" key={color} title={color} style={{ backgroundColor: color }} />
                        ))}
                      </div>
                      <p class="result-layout">{screen.layout_summary}</p>
                      <div class="result-tags">
                        {screen.tags.slice(0, 6).map((tag) => <span class="tag" key={tag}>{tag}</span>)}
                      </div>
                      <div class="result-card-foot">
                        <span>{screen.width}×{screen.height} · {formatBytes(screen.size_bytes)}</span>
                        <button type="button" class="link-button" onClick={() => openLibrary('screen', screen.screen_id)}>
                          打开资料记录 <v-icon icon="mdi-arrow-top-right" size="14" />
                        </button>
                      </div>
                    </article>
                  ))}
                </div>
              </section>
            )}
          </div>

          <aside class="competitor-side">
            <section class="panel side-sticky">
              <h2>入库清单</h2>
              <p class="muted side-lead">完成右侧检查后提交，系统将在一个本地流程内完成资产去重、证据关联与全文索引。</p>
              <div class="check-list">
                {checklist.value.map((item) => (
                  <div class={['check-item', item.done ? 'is-done' : '']} key={item.label}>
                    <span class="check-icon"><v-icon icon={item.done ? 'mdi-check' : 'mdi-circle-outline'} size="16" /></span>
                    <div>
                      <strong>{item.label}</strong>
                      <span>{item.hint}</span>
                    </div>
                  </div>
                ))}
              </div>

              <div class="summary-grid">
                <div><span>竞品应用</span><strong>{form.appName.trim() || '待填写'}</strong></div>
                <div><span>界面截图</span><strong>{shots.value.length} 张 · {formatBytes(totalBytes.value)}</strong></div>
                <div><span>权利依据</span><strong>{rightsOptions.find((item) => item.value === form.rightsBasis)?.title.split('（')[0]}</strong></div>
              </div>

              <div class="hint-box">
                <div class="field-label">将自动完成</div>
                <ul class="hint-list">
                  <li>提取尺寸、方向、主色板与对比度等视觉元数据</li>
                  <li>为每张截图创建受权利约束的资产与证据记录</li>
                  <li>生成应用档案与界面参考记录，并写入全文检索索引</li>
                  <li>保留原始截图、来源链接与权利声明供导出核验</li>
                </ul>
              </div>
              <div class="hint-box subtle">
                <div class="field-label">数据边界</div>
                <p>图片只发送到本地 Workbench 服务（127.0.0.1）；不会调用外部 OCR 或视觉云服务。界面文字由你补充或由后续分析任务生成。</p>
              </div>
            </section>
          </aside>
        </div>
      </div>
    )
  },
})
