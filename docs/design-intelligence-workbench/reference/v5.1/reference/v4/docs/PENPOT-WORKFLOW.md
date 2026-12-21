# PENPOT WORKFLOW — 文件组织、绘制、评审与交接

## 1. Penpot 是正式设计文件的唯一事实来源

Engine 保存参考案例和设计知识；Penpot 保存本项目正式设计页面、组件、样式、Token 和原型。Engine 中的 PenpotLink 只保存引用、映射和验证摘要，不复制完整设计文件结构。

## 2. 建议文件页面结构

```text
<Project Name>
  00 - Cover & Brief
  01 - Research References       # 只放许可允许的参考/链接摘要
  02 - Design Direction
  03 - Foundations               # Color / Typography / Spacing / Grid
  04 - Components                # Components / Variants
  05 - User Flows                 # Flow map / Prototype map
  10 - Screens                   # 正式页面
  90 - Experiments               # 未批准探索稿
  99 - Archive                   # 归档，不自动删除
```

页面命名可按项目规模调整，不强制所有项目都创建全部页面。

## 3. Agent 绘制流程

1. 通过 Penpot Gateway Inspect 读取现有文件，先复用组件和 Token。
2. 在 Engine 中确认 Design Direction 和 Reference Lock。
3. 生成页面树、组件清单和交互清单。
4. 创建 ChangeSet，描述新建/修改的页面、节点和影响范围。
5. 用户批准后分批执行。
6. 读回 Penpot 文件，验证组件、样式、尺寸和节点映射。
7. 导出预览用于人工检查。

## 4. 组件规则

- 先检查已有组件，不能创建重复组件。
- 组件命名反映语义职责，不用无意义的 `Frame 123`。
- 建立明确的 Variants / States。
- 颜色、字体、间距、圆角优先使用 Token。
- 页面结构与交互状态分离，Loading/Empty/Error/Success 不可遗漏。
- 组件复用不等于把每一屏做成相同模板。

## 5. 评审循环

Review Issue 字段：
- `title`、`original_feedback`、`agent_interpretation`
- `project_id`、`penpot_link_id`、`page_ref`、`node_ref`
- `viewport_hint`、`screenshot_ref`
- `acceptance_criteria[]`、`severity`、`status`
- `change_set_id`、`verification_report`、`user_resolution`

状态：`open → understood → planned → awaiting_approval → applying → verifying → resolved`；也可 `needs_clarification` 或 `rejected`。

第一版可在工作台创建 Issue 并关联 Penpot 节点。原生 Penpot 评论同步是增强能力，必须先确认上游 Plugin API 是否提供实际可用的评论接口。

## 6. Final Approval

定稿前至少确认：
- 关键用户任务流程完整；
- 组件和 Token 一致；
- 页面状态覆盖；
- 平台约定、可访问性和触控尺寸；
- 所有页面可由 Screen Spec 对应；
- 原型跳转和关键交互可演示；
- 所有待解决的 Review Issue 已关闭或明确延期。
