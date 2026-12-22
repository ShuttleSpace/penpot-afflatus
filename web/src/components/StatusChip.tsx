import { defineComponent, computed } from 'vue'
import { statusLabel } from '../format'

const tones: Record<string, string> = {
  success: 'success', active: 'success', completed: 'success', verified: 'success', applied: 'success', approved: 'success', confirmed: 'success', resolved: 'success', verified_source: 'success',
  warning: 'warning', queued: 'info', running: 'info', draft: 'info', proposed: 'info', pending: 'warning', pending_review: 'warning', machine_extracted: 'info', extracted: 'info', needs_reconciliation: 'warning', partial: 'warning',
  error: 'error', failed: 'error', rejected: 'error', cancelled: 'error', timed_out: 'error', open: 'warning', blocked: 'error', invalidated: 'error',
  user_owned: 'success', open_licensed: 'info', authorized_external: 'info', transient_external: 'warning', unknown: 'default',
  supported: 'success', unsupported: 'default',
}

export default defineComponent({
  name: 'StatusChip',
  props: {
    status: { type: String, default: '' },
    label: { type: String, default: '' },
    size: { type: String, default: 'small' },
  },
  setup(props) {
    const color = computed(() => tones[props.status] ?? 'default')
    return () => (
      <v-chip size={props.size} color={color.value} variant="tonal" class="status-chip">
        <span class={`status-dot ${color.value === 'default' ? '' : color.value}`} />
        {props.label || statusLabel(props.status)}
      </v-chip>
    )
  },
})
