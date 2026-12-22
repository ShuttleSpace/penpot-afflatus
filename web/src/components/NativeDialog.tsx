import { defineComponent, nextTick, onMounted, ref, watch } from 'vue'

export default defineComponent({
  name: 'NativeDialog',
  props: {
    open: { type: Boolean, required: true },
    title: { type: String, required: true },
    width: { type: String, default: '560px' },
  },
  emits: ['close'],
  setup(props, { slots, emit }) {
    const dialog = ref<HTMLDialogElement | null>(null)
    const titleId = `dialog-title-${Math.random().toString(36).slice(2, 8)}`

    const sync = async () => {
      await nextTick()
      const el = dialog.value
      if (!el) return
      if (props.open && !el.open) el.showModal()
      else if (!props.open && el.open) el.close()
    }
    watch(() => props.open, sync, { immediate: true })
    onMounted(sync)

    return () => (
      <dialog
        ref={dialog}
        class="native-dialog"
        style={{ maxWidth: props.width }}
        aria-labelledby={titleId}
        onCancel={(event: Event) => { event.preventDefault(); emit('close') }}
        onClick={(event: MouseEvent) => { if (event.target === dialog.value) emit('close') }}
      >
        <div class="dialog-head">
          <h2 id={titleId} class="dialog-title">{props.title}</h2>
        </div>
        <div class="dialog-body">{slots.default?.()}</div>
        {slots.actions && <div class="dialog-actions">{slots.actions()}</div>}
      </dialog>
    )
  },
})
