import { ref } from 'vue'

export interface RouteState {
  path: string
  segments: string[]
  query: Record<string, string>
}

function parseHash(): RouteState {
  const raw = window.location.hash.replace(/^#\/?/, '')
  const [pathPart, queryPart = ''] = raw.split('?')
  const path = pathPart || 'projects'
  const query: Record<string, string> = {}
  new URLSearchParams(queryPart).forEach((value, key) => { query[key] = value })
  return { path, segments: path.split('/').filter(Boolean), query }
}

export const route = ref<RouteState>(parseHash())
window.addEventListener('hashchange', () => { route.value = parseHash() })

export function navigate(path: string, query?: Record<string, string | number | undefined | null>): void {
  const params = new URLSearchParams()
  if (query) {
    for (const [key, value] of Object.entries(query)) {
      if (value !== undefined && value !== null && value !== '') params.set(key, String(value))
    }
  }
  const queryString = params.toString()
  const target = `#/${path.replace(/^\/?/, '')}${queryString ? `?${queryString}` : ''}`
  if (window.location.hash !== target) window.location.hash = target
}
