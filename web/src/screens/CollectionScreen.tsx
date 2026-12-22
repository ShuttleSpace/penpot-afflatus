import { defineComponent, ref } from 'vue'
import PageHeader from '../components/PageHeader'
import ImportScreen from './ImportScreen'
import CompetitorScreen from './CompetitorScreen'

export default defineComponent({
  name: 'CollectionScreen',
  setup() {
    const tab = ref<'screenshots' | 'import'>('screenshots')
    return () => (
      <div class="page">
        <PageHeader
          title="资产采集"
          description="把竞品与参考界面统一收进资料库：上传截图自动提取文字、布局和配色，或通过清单导入已有设计文件。"
        />
        <div class="tab-bar" role="tablist" aria-label="采集方式">
          <button type="button" role="tab" aria-selected={tab.value === 'screenshots'} class={['tab-button', tab.value === 'screenshots' ? 'is-active' : '']} onClick={() => (tab.value = 'screenshots')}>
            <v-icon icon="mdi-image-multiple-outline" size="18" /> 竞品截图提取
          </button>
          <button type="button" role="tab" aria-selected={tab.value === 'import'} class={['tab-button', tab.value === 'import' ? 'is-active' : '']} onClick={() => (tab.value = 'import')}>
            <v-icon icon="mdi-tray-arrow-down" size="18" /> 导入已有资产
          </button>
        </div>
        {tab.value === 'screenshots' ? <CompetitorScreen embedded /> : <ImportScreen embedded />}
      </div>
    )
  },
})
