import { defineComponent } from 'vue'

export default defineComponent({
  name: 'EmptyState',
  props: {
    icon: { type: String, default: 'mdi-tray-outline' },
    title: { type: String, required: true },
    description: { type: String, default: '' },
    actionLabel: { type: String, default: '' },
  },
  emits: ['action'],
  setup(props, { emit, slots }) {
    return () => (
      <div class="empty-state">
        <v-icon icon={props.icon} size="34" />
        <div class="empty-title">{props.title}</div>
        {props.description && <p class="empty-desc">{props.description}</p>}
        {slots.default?.()}
        {props.actionLabel && (
          <v-btn color="primary" class="mt-2" onClick={() => emit('action')}>{props.actionLabel}</v-btn>
        )}
      </div>
    )
  },
})
