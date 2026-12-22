import { computed, onMounted } from 'vue'
import { useTheme } from 'vuetify'
import { route, navigate } from './router'
import { state, dismissToast, refreshHealth, toggleTheme } from './store'
import ProjectsScreen from './screens/ProjectsScreen'
import ProjectScreen from './screens/ProjectScreen'
import LibraryScreen from './screens/LibraryScreen'
import CollectionScreen from './screens/CollectionScreen'
import PenpotScreen from './screens/PenpotScreen'
import HandoffsScreen from './screens/HandoffsScreen'
import SettingsScreen from './screens/SettingsScreen'

interface NavItem { label: string; path: string; icon: string; match: (path: string) => boolean }
const navGroups: { items: NavItem[] }[] = [
  {
    items: [
      { label: '项目', path: '/projects', icon: 'mdi-view-grid-outline', match: (p) => p.startsWith('projects') },
      { label: '资产采集', path: '/assets', icon: 'mdi-image-multiple-outline', match: (p) => p.startsWith('assets') || p.startsWith('import') || p.startsWith('competitors') },
      { label: '资料库', path: '/library', icon: 'mdi-bookshelf', match: (p) => p.startsWith('library') },
      { label: 'Penpot 设计', path: '/penpot', icon: 'mdi-palette-swatch-outline', match: (p) => p.startsWith('penpot') },
      { label: '设计交付', path: '/handoffs', icon: 'mdi-package-variant-closed', match: (p) => p.startsWith('handoffs') },
    ],
  },
  {
    items: [
      { label: '设置', path: '/settings', icon: 'mdi-tune-variant', match: (p) => p.startsWith('settings') || p.startsWith('tools') },
    ],
  },
]

export default {
  name: 'App',
  setup() {
    const theme = useTheme()
    onMounted(() => {
      void refreshHealth()
      document.documentElement.dataset.theme = state.theme
    })

    const pageKey = computed(() => route.value.path.split('/')[0] || 'projects')
    const isActive = (item: NavItem) => item.match(route.value.path)

    function go(event: MouseEvent, path: string) {
      event.preventDefault()
      navigate(path)
    }
    function onToggleTheme() {
      toggleTheme()
      theme.change(state.theme === 'dark' ? 'dark' : 'light')
    }

    function renderRoute() {
      const key = pageKey.value
      if (key === 'projects') return route.value.segments[1] ? <ProjectScreen /> : <ProjectsScreen />
      if (key === 'library') return <LibraryScreen />
      if (key === 'assets' || key === 'competitors' || key === 'import') return <CollectionScreen />
      if (key === 'penpot') return <PenpotScreen />
      if (key === 'handoffs') return <HandoffsScreen />
      if (key === 'settings' || key === 'tools') return <SettingsScreen />
      return <ProjectsScreen />
    }

    const currentLabel = computed(() => {
      for (const group of navGroups) {
        for (const item of group.items) if (isActive(item)) return item.label
      }
      return '项目'
    })

    return () => (
      <div class="app-shell">
        <aside class="sidebar" aria-label="主导航">
          <a class="brand" href="#/projects" onClick={(e: MouseEvent) => go(e, '/projects')}>
            <span class="brand-mark" aria-hidden="true">DI</span>
            <span class="brand-text">
              <strong>Design Intelligence</strong>
              <span>Workbench</span>
            </span>
          </a>

          <nav class="nav-groups">
            {navGroups.map((group, gi) => (
              <div class="nav-group" key={gi}>
                {group.items.map((item) => (
                  <a
                    key={item.path}
                    href={`#${item.path}`}
                    class={['nav-item', isActive(item) ? 'is-active' : '']}
                    aria-current={isActive(item) ? 'page' : undefined}
                    onClick={(e: MouseEvent) => go(e, item.path)}
                  >
                    <v-icon icon={item.icon} size="20" />
                    <span>{item.label}</span>
                  </a>
                ))}
              </div>
            ))}
          </nav>

          <div class="sidebar-foot">
            <div class="service-state">
              <span class={['status-dot', state.health ? 'success' : state.healthError ? 'danger' : 'warning']} />
              <div>
                <div class="service-title">{state.health ? '本地服务已连接' : state.healthError ? '本地服务未连接' : '正在连接'}</div>
                <div class="service-sub">{state.health ? `${state.health.tools} 个能力可用` : '请检查服务是否启动'}</div>
              </div>
            </div>
          </div>
        </aside>

        <div class="workspace">
          <header class="topbar">
            <div class="topbar-crumb">
              <span class="muted">Design Intelligence Workbench</span>
              <v-icon icon="mdi-chevron-right" size="16" />
              <span class="crumb-current">{currentLabel.value}</span>
            </div>
            <div class="topbar-actions">
              <button
                type="button"
                class="icon-button"
                aria-label={state.theme === 'dark' ? '切换到浅色模式' : '切换到深色模式'}
                onClick={onToggleTheme}
              >
                <v-icon icon={state.theme === 'dark' ? 'mdi-weather-sunny' : 'mdi-weather-night'} size="20" />
              </button>
            </div>
          </header>

          <main class="main-content" id="main">
            {renderRoute()}
          </main>
        </div>

        <div class="toast-stack" aria-live="polite">
          {state.toasts.map((toast) => (
            <div key={toast.id} class={['toast', `toast-${toast.tone}`]}>
              <v-icon icon={toast.tone === 'success' ? 'mdi-check-circle-outline' : toast.tone === 'error' ? 'mdi-alert-circle-outline' : 'mdi-information-outline'} size="18" />
              <span>{toast.message}</span>
              <button type="button" class="toast-close" aria-label="关闭提示" onClick={() => dismissToast(toast.id)}>
                <v-icon icon="mdi-close" size="16" />
              </button>
            </div>
          ))}
        </div>
      </div>
    )
  },
}
