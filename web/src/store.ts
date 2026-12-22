import { reactive } from 'vue'
import { getJson, ApiRequestError } from './api'
import type { Health, Project } from './types'

export interface ToastItem {
  id: number
  tone: 'success' | 'error' | 'info'
  message: string
}

export const state = reactive({
  health: null as Health | null,
  healthError: '',
  healthLoading: false,
  projects: [] as Project[],
  projectsLoading: false,
  projectsError: '',
  theme: 'light' as 'light' | 'dark',
  toasts: [] as ToastItem[],
})

let toastSeq = 0

export function errorMessage(error: unknown): string {
  if (error instanceof ApiRequestError) return error.message
  if (error instanceof Error) return error.message
  return String(error)
}

export function notify(message: string, tone: ToastItem['tone'] = 'info'): void {
  const id = ++toastSeq
  state.toasts.push({ id, tone, message })
  window.setTimeout(() => dismissToast(id), tone === 'error' ? 7000 : 4200)
}

export function dismissToast(id: number): void {
  const index = state.toasts.findIndex((item) => item.id === id)
  if (index >= 0) state.toasts.splice(index, 1)
}

export function initTheme(): void {
  const saved = window.localStorage.getItem('diw-theme')
  if (saved === 'light' || saved === 'dark') {
    state.theme = saved
  } else if (window.matchMedia?.('(prefers-color-scheme: dark)').matches) {
    state.theme = 'dark'
  }
  applyTheme()
  window.matchMedia?.('(prefers-color-scheme: dark)').addEventListener('change', (event) => {
    if (!window.localStorage.getItem('diw-theme')) {
      state.theme = event.matches ? 'dark' : 'light'
      applyTheme()
    }
  })
}

export function applyTheme(): void {
  document.documentElement.dataset.theme = state.theme
}

export function toggleTheme(): void {
  state.theme = state.theme === 'dark' ? 'light' : 'dark'
  window.localStorage.setItem('diw-theme', state.theme)
  applyTheme()
}

export async function refreshHealth(): Promise<void> {
  state.healthLoading = true
  state.healthError = ''
  try {
    state.health = await getJson<Health>('/api/v1/health')
  } catch (error) {
    state.health = null
    state.healthError = errorMessage(error)
  } finally {
    state.healthLoading = false
  }
}

export async function refreshProjects(): Promise<void> {
  state.projectsLoading = true
  state.projectsError = ''
  try {
    const { callTool } = await import('./api')
    state.projects = await callTool<Project[]>('di_list_projects')
  } catch (error) {
    state.projects = []
    state.projectsError = errorMessage(error)
  } finally {
    state.projectsLoading = false
  }
}

export function useAppStore() {
  return { state, notify, errorMessage, dismissToast, refreshHealth, refreshProjects, toggleTheme, applyTheme }
}
