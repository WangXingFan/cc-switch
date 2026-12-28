# DeepSeek Harness 与 WorkBuddy 接入

本次以 `main` 的恢复提交 `1efad726b` 为基础，沿用 v3.20.9 的界面和供应商管理方式。该提交已将未完成的 Antigravity 移植留在独立工作分支，本次不恢复其路由和聚合代码。

## 功能入口

| 应用 | 入口与能力 |
| --- | --- |
| DeepSeek Harness | 应用切换器选择 DeepSeek Harness；供应商卡片支持添加到原生配置、编辑、移除和删除；支持 Chat Completions、Responses、Anthropic Messages。Web 与 Desktop 共用账号、凭据、Skills、AGENTS.md、会话和用量。 |
| DeepSeek 官方账号 | 设置 → 认证 → DeepSeek Harness，浏览器登录、取消登录、退出及手动刷新余额。 |
| WorkBuddy | 应用切换器选择 WorkBuddy；供应商展开成原生 models.json 中的模型，支持预设、多个模型和高级原生配置。保留其他供应商、用户模型以及模型的独立参数。 |
| WorkBuddy 官方账号 | 设置 → 认证 → WorkBuddy，选择国内版 / WorkBuddy AI，收录客户端当前登录、切换、删除本机副本、准备新登录和查询积分。切换前需退出对应客户端。两版凭据分别保存。 |
| 配置目录 | 设置 → 认证中各应用的自定义目录；DSH 未覆盖时尊重 DSH_HOME；WorkBuddy 两个版本分别设置目录。 |
| CLI 与桌面端 | 设置 → 关于中安装、更新和管理 DSH CLI；授权区显示 DSH 桌面端位置和版本。桌面端附带的 CLI 由桌面端更新，不作为独立 CLI 升级或卸载。 |
| MCP / Skills / 提示词 | 沿用现有管理入口，新增两个应用的勾选同步。DSH 提示词使用 AGENTS.md，WorkBuddy 使用 MEMORY.md。 |
| 会话与用量 | 现有会话页增加两个来源，沿用正文搜索及结构化阅读；用量按本地日志增量导入、去重。DSH 压缩日志只读取完整帧，Web/Desktop 记录合并；WorkBuddy 包括子代理用量。会话恢复和删除由原生客户端处理。 |

## 一并移植的修复

- 保存设置时，在写锁内保留最新当前供应商，防止旧设置页面覆盖刚完成的切换（上游 `89b4612a5`）。
- Codex 转换请求与用量读取最后一个有效的 `configuration_update.reasoning.effort`，使会话中途调整思考强度生效（上游 `866a655f7` / `faaabf99e`）。
- DSH 写入原生 profiles 与凭据时共同提交并回滚，保留用户 YAML 条目和其他插件；同一文件的目录链接别名去重，避免重复取锁。
- WorkBuddy 识别新旧凭据目录及国内版/国际版的文件名、安装位置，拒绝跨版本共用凭据目录，防止账号切换互相覆盖。
- 从原生配置移除供应商前保存客户端的最新编辑，之后重新添加仍保留参数和凭据。
- DSH 桌面端附带的 CLI 不经独立 npm 更新或卸载。

## 本地路由与多 Key

在设置中开启本地路由开关的显示，切换到 DSH 或 WorkBuddy 后，在顶部开启该应用的路由。两者都允许多个供应商共存，客户端选择的供应商决定请求发往哪一家。DSH 只接管由 CC Switch 添加或保存的自定义供应商，WorkBuddy 只接管带供应商归属标记的模型。

在供应商编辑器中添加多个 API Key 后，可选择轮询、随机或固定。轮询和随机只在本地路由开启时生效，直连使用首个有效 Key 或固定选中的 Key。WorkBuddy 中自带专属地址或 Key 的模型使用自己的配置。关闭路由时恢复原始地址和凭据。两个应用都不使用跨供应商故障转移。Grok Build 保留直连。

## 验证

编译、格式化、前后端测试和界面预览全部交给 [Upstream Maintenance](https://github.com/WangXingFan/cc-switch/actions/workflows/selected-feature-port.yml?query=branch%3Afeat%2Fdsh-workbuddy-20261227) 工作流。前端覆盖 2,278 项测试；后端覆盖 Windows / Linux 的库测试与全部集成测试。预览工件包含 DSH、WorkBuddy 供应商表单和认证页，并回归热力图、WebDAV、S3 页面。账号和界面预览使用模拟数据，真实官方账号登录及额度查询需在对应客户端中使用。
