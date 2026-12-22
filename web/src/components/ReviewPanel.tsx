import { reactive, ref } from 'vue'
import { callTool } from '../api'
import { dateShort, linesText, splitLines } from '../format'
import { useAppStore } from '../store'
import type { ReviewIssue } from '../types'
import EmptyState from './EmptyState'
import NativeDialog from './NativeDialog'
import StatusChip from './StatusChip'

export function ReviewPanel(props: { projectId: string; issues: ReviewIssue[]; onSaved?: () => void }) {
  const store = useAppStore()
  const open = ref(false)
  const saving = ref(false)
  const form = reactive({ title: '', original_feedback: '', acceptance_criteria: '' })

  async function save() {
    if (!form.title.trim() || !form.original_feedback.trim()) {
      store.notify('请填写问题标题与原始反馈', 'error')
      return
    }
    saving.value = true
    try {
      await callTool('di_create_review_issue', {
        project_id: props.projectId,
        title: form.title.trim(),
        original_feedback: form.original_feedback.trim(),
        acceptance_criteria: splitLines(form.acceptance_criteria),
      })
      store.notify('评审问题已创建')
      open.value = false
      Object.assign(form, { title: '', original_feedback: '', acceptance_criteria: '' })
      props.onSaved?.()
    } catch (error) {
      store.notify(store.errorMessage(error), 'error')
    } finally {
      saving.value = false
    }
  }

  return (
    <section class="panel">
      <div class="panel-head">
        <div>
          <h2>评审问题</h2>
          <p class="muted">记录来自真实评审或用户反馈的问题与可验收标准。</p>
        </div>
        <v-btn color="primary" onClick={() => (open.value = true)}>新建评审问题</v-btn>
      </div>

      {props.issues.length === 0 ? (
        <EmptyState title="暂无评审问题" description="把真实反馈记录为可追踪的问题，并写明验收标准。" />
      ) : (
        <div class="item-list">
          {props.issues.map((issue) => (
            <article class="list-card" key={issue.id}>
              <div class="row-between">
                <div class="row gap">
                  <StatusChip status={issue.status} />
                  <strong>{issue.title}</strong>
                </div>
                <span class="muted small">{dateShort(issue.created_at)}</span>
              </div>
              <p>{issue.original_feedback || issue.original_text || '—'}</p>
              {issue.acceptance_criteria?.length ? (
                <div>
                  <div class="field-label">验收标准</div>
                  <ul>{issue.acceptance_criteria.map((item) => <li key={item}>{item}</li>)}</ul>
                </div>
              ) : <p class="muted small">尚未填写验收标准。</p>}
            </article>
          ))}
        </div>
      )}

      <NativeDialog open={open.value} title="新建评审问题" onClose={() => (open.value = false)}>
        <div class="form-stack">
          <v-text-field v-model={form.title} label="问题标题" placeholder="例如：登录按钮在深色背景下对比度不足" />
          <v-textarea v-model={form.original_feedback} label="原始反馈" rows={4} placeholder="保留真实反馈原文，不改写含义" />
          <v-textarea v-model={form.acceptance_criteria} label="验收标准（每行一条）" rows={3} placeholder="例如：正文对比度达到 WCAG AA" />
        </div>
        {{
          actions: () => (
            <>
              <v-btn variant="text" onClick={() => (open.value = false)} disabled={saving.value}>取消</v-btn>
              <v-btn color="primary" onClick={save} loading={saving.value}>创建问题</v-btn>
            </>
          ),
        }}
      </NativeDialog>
    </section>
  )
}
