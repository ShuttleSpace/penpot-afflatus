import { defineComponent, computed } from 'vue'

export default defineComponent({
  name: 'JsonBlock',
  props: { value: { type: null, default: null } },
  setup(props) {
    const text = computed(() => {
      if (typeof props.value === 'string') return props.value
      try { return JSON.stringify(props.value, null, 2) } catch { return String(props.value) }
    })
    return () => <pre class="mono-block">{text.value}</pre>
  },
})
