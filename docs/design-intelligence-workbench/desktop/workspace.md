# 桌面工作台

项目侧栏、参考资料画廊、知识检索、设计审查、任务中心与交付视图。默认渐进引导，支持直接操作和对话入口。大列表虚拟化，缩略图按需加载，后台任务不阻塞 UI。

视觉方向采用 `docs/design-intelligence-workbench/quality/PRODUCT-UX-STYLE.md` 定义的 Quiet Studio：精准、安静、专业、内容优先。优先使用语义 Tokens 和共享组件；卡片、阴影、渐变、徽章和动效必须有具体任务理由，不作为默认装饰。新页面与大改版须遵循 `docs/design-intelligence-workbench/quality/ANTI-AI-SLOP-DESIGN.md` 并通过 `docs/design-intelligence-workbench/quality/VISUAL-REVIEW-CHECKLIST.md`。

多窗口与会话恢复按平台能力验证后实现。桌面交互必须支持键盘操作、可见焦点、可读状态、长内容与窗口缩放；不能截图时明确标记视觉验收未运行。
