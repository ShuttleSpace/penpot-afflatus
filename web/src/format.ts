export function formatDate(value?: string | null): string {
  if (!value) return '—'
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return value
  return new Intl.DateTimeFormat('zh-CN', {
    year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit',
  }).format(date)
}

export function formatBytes(bytes?: number | null): string {
  if (bytes === null || bytes === undefined) return '—'
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`
}

export function statusLabel(status?: string | null): string {
  const map: Record<string, string> = {
    draft: '草稿', active: '进行中', archived: '已归档',
    open: '待处理', resolved: '已解决', closed: '已关闭',
    queued: '排队中', running: '运行中', completed: '已完成', failed: '失败', cancelled: '已取消', timed_out: '已超时',
    applied: '已应用', verified: '已验证', approved: '已批准',
    extracted: '待验证', standalone: '已独立', verified_source: '来源已验证', needs_reconciliation: '待人工核对', user_owned: '用户自有', open_licensed: '开放许可', authorized_external: '授权外部', transient_external: '临时外部', unknown: '未知来源',
  }
  return status ? map[status] ?? status : '—'
}

export function percent(value?: number | null): string {
  if (value === null || value === undefined || Number.isNaN(value)) return '—'
  return `${Math.round(value * 100)}%`
}

export function entityTypeLabel(type: string): string {
  const map: Record<string, string> = {
    app: '应用', screen: '页面', flow: '流程', pattern: '模式', style: '风格', asset: '资产',
  }
  return map[type] ?? type
}

export function capabilityLabel(capability: string): string {
  const map: Record<string, string> = { ocr: 'OCR 文字识别', vision: '视觉理解', embedding: '向量嵌入' }
  return map[capability] ?? capability
}

export function splitLines(text: string): string[] {
  return text.split('\n').map((line) => line.trim()).filter(Boolean)
}

export function linesText(items?: string[] | null): string {
  return (items ?? []).join('\n')
}

export function dateShort(value?: string | null): string {
  if (!value) return '—'
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return value
  return new Intl.DateTimeFormat('zh-CN', { month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' }).format(date)
}

export function parseJsonInput(text: string): unknown {
  const trimmed = text.trim()
  if (!trimmed) return null
  try {
    return JSON.parse(trimmed)
  } catch {
    throw new Error('JSON 格式无效，请检查后重试')
  }
}
