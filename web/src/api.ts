export interface Meta {
  request_id?: string
  api_version?: string
}

export interface ApiEnvelope<T> {
  data: T
  meta: Meta
}

export class ApiRequestError extends Error {
  status: number
  code: string
  retryable: boolean
  constructor(status: number, code: string, message: string, retryable = false) {
    super(message)
    this.name = 'ApiRequestError'
    this.status = status
    this.code = code
    this.retryable = retryable
  }
}

const BASE = (import.meta.env.VITE_API_BASE as string | undefined) ?? ''

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers)
  if (init?.body && !headers.has('Content-Type')) headers.set('Content-Type', 'application/json')
  let response: Response
  try {
    response = await fetch(`${BASE}${path}`, { ...init, headers })
  } catch (e) {
    throw new ApiRequestError(0, 'NETWORK_ERROR', `无法连接本地服务：${(e as Error).message}`, true)
  }
  let payload: unknown = null
  const text = await response.text()
  if (text) {
    try {
      payload = JSON.parse(text)
    } catch {
      throw new ApiRequestError(response.status, 'INVALID_RESPONSE', text.slice(0, 300), false)
    }
  }
  const body = payload as { data?: T; error?: { code?: string; message?: string; retryable?: boolean } } | null
  if (!response.ok) {
    const error = body?.error
    throw new ApiRequestError(
      response.status,
      error?.code ?? 'HTTP_ERROR',
      error?.message ?? `请求失败（${response.status}）`,
      error?.retryable ?? false,
    )
  }
  if (!body || !('data' in body)) {
    throw new ApiRequestError(response.status, 'INVALID_RESPONSE', '服务返回缺少 data 字段', false)
  }
  return body.data as T
}

export function getJson<T>(path: string): Promise<T> {
  return request<T>(path)
}

export function postJson<T>(path: string, body: unknown = {}): Promise<T> {
  return request<T>(path, { method: 'POST', body: JSON.stringify(body) })
}

export function putJson<T>(path: string, body: unknown = {}): Promise<T> {
  return request<T>(path, { method: 'PUT', body: JSON.stringify(body) })
}

export function callTool<T = unknown>(name: string, args: Record<string, unknown> = {}): Promise<T> {
  return postJson<T>(`/api/v1/tools/${encodeURIComponent(name)}`, args)
}

export const CALLER_SUBJECT = 'human:web-workbench'
