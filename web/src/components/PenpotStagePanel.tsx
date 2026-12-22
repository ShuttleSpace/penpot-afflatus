import { navigate } from '../router'
import { useAppStore } from '../store'

export function PenpotStagePanel(_props: { projectId: string }) {
  const store = useAppStore()
  return (
    <section class="panel panel-pad">
      <div class="panel-head">
        <div>
          <h2>在 Penpot 中完成原型与界面设计</h2>
          <p class="muted">需求与参考资料确认后，连接 Penpot 会话，在目标文件中绘制原型和界面，再回到这里记录评审意见。</p>
        </div>
        <v-btn color="primary" prepend-icon="mdi-palette-swatch-outline" onClick={() => navigate('/penpot')}>打开 Penpot 工作区</v-btn>
      </div>
      <div class="stage-checklist">
        <div class="stage-check"><v-icon icon="mdi-numeric-1-circle-outline" /><span>在「Penpot 工作区」配置并检测本地 Penpot 服务，选择目标文件。</span></div>
        <div class="stage-check"><v-icon icon="mdi-numeric-2-circle-outline" /><span>读取页面与设计系统，确认现有颜色、字体和组件。</span></div>
        <div class="stage-check"><v-icon icon="mdi-numeric-3-circle-outline" /><span>创建 ChangeSet，先预览并人工批准，再应用和读回验证。</span></div>
        <div class="stage-check"><v-icon icon="mdi-numeric-4-circle-outline" /><span>在「评审与迭代」记录问题，回到需求阶段调整后继续迭代。</span></div>
      </div>
      <div class="row gap wrap mt-3">
        <v-btn variant="outlined" onClick={() => navigate('/settings/penpot')}>Penpot 连接设置</v-btn>
        <span class="muted small">当前状态：{store.state.health?.penpot_configured ? '已配置' : '未配置'}</span>
      </div>
    </section>
  )
}
