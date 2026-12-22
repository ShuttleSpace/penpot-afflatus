import 'vuetify/styles'
import '@mdi/font/css/materialdesignicons.css'
import '../styles.css'
import { createVuetify } from 'vuetify'
import * as components from 'vuetify/components'
import * as directives from 'vuetify/directives'

export const vuetify = createVuetify({
  components,
  directives,
  theme: {
    defaultTheme: 'light',
    themes: {
      light: {
        dark: false,
        colors: {
          background: '#f1efe9',
          surface: '#f8f7f3',
          'surface-bright': '#ffffff',
          'surface-variant': '#e7e4db',
          'on-background': '#1c2421',
          'on-surface': '#1c2421',
          primary: '#2e5d50',
          secondary: '#53605a',
          success: '#2f6b4f',
          warning: '#9a6a1f',
          error: '#a33f35',
          info: '#3d5f7a',
        },
      },
      dark: {
        dark: true,
        colors: {
          background: '#111513',
          surface: '#171c19',
          'surface-bright': '#1e2521',
          'surface-variant': '#27312b',
          'on-background': '#ecf0ea',
          'on-surface': '#ecf0ea',
          primary: '#79b8a2',
          secondary: '#aeb9b1',
          success: '#6fb38f',
          warning: '#d2a35e',
          error: '#e08076',
          info: '#86aac7',
        },
      },
    },
  },
  defaults: {
    VBtn: { rounded: 'md', elevation: 0 },
    VTextField: { variant: 'outlined', density: 'comfortable', color: 'primary', hideDetails: 'auto' },
    VTextarea: { variant: 'outlined', density: 'comfortable', color: 'primary', hideDetails: 'auto' },
    VSelect: { variant: 'outlined', density: 'comfortable', color: 'primary', hideDetails: 'auto' },
    VCard: { elevation: 0, rounded: 'lg', border: true },
    VDialog: { maxWidth: 560 },
    VAlert: { variant: 'tonal', density: 'comfortable' },
  },
})
