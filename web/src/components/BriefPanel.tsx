import { computed, ref, watch } from 'vue'
import { callTool } from '../api'
import { useAppStore } from '../store'
import { linesText, splitLines } from '../format'
import type { Brief } from '../types'
import EmptyState from './EmptyState'

export function BriefPanel(props: { projectId: string; brief: Brief | null; onSaved?: () => void }) {
  const store = useAppStore()
  const editing = ref(false)
  const saving = ref(false)
  const facts = ref('')
  const assumptions = ref('')
  const unknowns = ref('')

  function reset() {
    facts.value = linesText(props.brief?.facts)
    assumptions.value = linesText(props.brief?.assumptions)
    unknowns.value = linesText(props.brief?.unknowns)
  }
  watch(() => props.brief, reset, { immediate: true, deep: true })

  const hasBrief = computed(() => Boolean(props.brief))

  async function save() {
    saving.value = true
    try {
      await callTool('di_update_design_brief', {
        project_id: props.projectId,
        expected_version: props.brief?.version ?? 0,
        content: {
          facts: splitLines(facts.value),
          assumptions: splitLines(assumptions.value),
          unknowns: splitLines(unknowns.value),
        },
      })
      store.notify('设计简报已保存')
      editing.value = false
      props.onSaved?.()
    } catch (error) {
      store.notify(store.errorMessage(error), 'error')
    } finally {
      saving.value = false
    }
  }

  return (
    <section class="panel" aria-labelledby="brief-heading">
      <div class="panel-head">
        <div>
          <h2 id="brief-heading">设计简报</h2>
          <p class="muted">项目事实、假设与待确认问题，是后续检索与交付的依据。</p>
        </div>
        <div class="actions">
          {props.brief && (
            <span class="meta">版本 {props.brief.version} · {props.brief.updated_by || '未知编辑者'}</span>
          )}
          {!editing.value && (
            <v-btn color="primary" onClick={() => (editing.value = true)}>
              {hasBrief.value ? '编辑简报' : '创建简报'}
            </v-btn>
          )}
        </div>
      </div>

      {!props.brief && !editing.value ? (
        <EmptyState
          title="还没有设计简报"
          description="先记录已确认的事实和仍需验证的假设，避免把推测当成需求。"
        >
          <v-btn color="primary" onClick={() => (editing.value = true)}>创建简报</v-btn>
        </EmptyState>
      ) : editing.value ? (
        <div class="form-stack">
          <v-textarea
            v-model={facts.value}
            label="已确认事实"
            placeholder="每行一条，例如：目标用户每天处理 200 张工单"
            rows={4}
            auto-grow
          />
          <v-textarea
            v-model={assumptions.value}
            label="设计假设"
            placeholder="每行一条，例如：用户更关注任务完成效率"
            rows={3}
            auto-grow
          />
          <v-textarea
            v-model={unknowns.value}
            label="未知与待确认"
            placeholder="每行一条，例如：是否需要离线模式"
            rows={3}
            auto-grow
          />
          <div class="actions">
            <v-btn variant="text" onClick={() => { reset(); editing.value = false }} disabled={saving.value}>取消</v-btn>
            <v-btn color="primary" onClick={save} loading={saving.value}>保存简报</v-btn>
          </div>
        </div>
      ) : (
        <div class="brief-grid">
          <article class="brief-block">
            <h3>已确认事实 <span class="count">{props.brief?.facts.length ?? 0}</span></h3>
            {props.brief?.facts.length ? (
              <ul>{props.brief.facts.map((item) => <li key={item}>{item}</li>)}</ul>
            ) : <p class="muted">尚未记录事实。</p>}
          </article>
          <article class="brief-block">
            <h3>设计假设 <span class="count">{props.brief?.assumptions.length ?? 0}</span></h3>
            {props.brief?.assumptions.length ? (
              <ul>{props.brief.assumptions.map((item) => <li key={item}>{item}</li>)}</ul>
            ) : <p class="muted">尚未记录假设。</p>}
          </article>
          <article class="brief-block">
            <h3>未知与待确认 <span class="count">{props.brief?.unknowns.length ?? 0}</span></h3>
            {props.brief?.unknowns.length ? (
              <ul>{props.brief.unknowns.map((item) => <li key={item}>{item}</li>)}</ul>
            ) : <p class="muted">没有待确认问题。</p>}
          </article>
        </div>
      )}
    </section>
  )
}
