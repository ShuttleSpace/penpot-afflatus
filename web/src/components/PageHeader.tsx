import { defineComponent } from 'vue'

export default defineComponent({
  name: 'PageHeader',
  props: {
    title: { type: String, required: true },
    description: { type: String, default: '' },
    eyebrow: { type: String, default: '' },
  },
  setup(props, { slots }) {
    return () => (
      <header class="page-header">
        <div>
          <h1 class="page-title">{props.title}</h1>
          {props.description && <p class="page-desc">{props.description}</p>}
        </div>
        {slots.actions && <div class="page-actions">{slots.actions()}</div>}
      </header>
    )
  },
})
