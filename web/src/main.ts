import { createApp } from 'vue'
import App from './App'
import { vuetify } from './plugins/vuetify'
import { initTheme } from './store'

initTheme()
createApp(App).use(vuetify).mount('#app')
