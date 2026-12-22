# LanBridge（岚桥）项目完整开发需求文档

- 文档版本：V1.0
- 项目代号：LanBridge
- 产品定位：Windows 专业级网络代理客户端（Advanced）
- 首发平台：Windows 10/11 x64
- 代理核心：Mihomo

## 1. 项目目标

开发一款独立品牌、独立 UI 与清晰分层架构的 Windows 代理客户端。产品参考 Clash Verge Rev 的成熟交互体验，但不复制其品牌或界面。首要目标是稳定管理 Mihomo，能够真实控制 Windows 系统代理、节点、规则和网络连接；所有功能必须接入真实运行时能力，不得用静态演示数据冒充已实现功能。

首期范围仅包含 Windows。暂不开发 macOS/Linux、账号系统、云端订阅平台和付费功能。

## 2. 技术选型

| 层级 | 技术 | 职责 |
|---|---|---|
| 桌面容器 | Tauri 2 | 窗口、托盘、安装包、前后端 IPC |
| 前端 | React 19 + TypeScript + Vite | 页面、交互、状态展示 |
| UI | Tailwind CSS + shadcn/ui（new-york）+ Lucide | 统一视觉与组件 |
| 状态 | Zustand + TanStack Query | 客户端状态、异步数据缓存 |
| 路由 | React Router | 页面路由 |
| 桌面后端 | Rust + Tokio + Reqwest + Serde | 系统集成、进程管理、配置与 API |
| 本地数据库 | SQLite | 应用设置、配置元数据、规则和日志 |
| 代理内核 | Mihomo | 协议、节点、代理组、规则、DNS、TUN、连接管理 |

### 2.1 三层架构

1. **React 前端层**：负责 UI、交互、展示和状态管理，通过 Tauri Commands 调用 Rust。不得直接管理 Mihomo 进程或修改 Windows 系统设置。
2. **Rust 桌面服务层**：统一负责 Mihomo 生命周期、配置生成、Controller API、Windows 系统代理、TUN 权限、进程管理、SQLite、安全和日志。
3. **Mihomo 核心层**：负责代理协议、节点、代理组、规则匹配、DNS、TUN、流量转发和连接状态。

前端不得绕过 Rust 直接访问本地 Controller。所有系统级操作必须由 Rust 统一封装。

## 3. Mihomo 集成规范

- 采用 Sidecar 方式集成 Mihomo，随应用安装包分发。
- 启动流程：检查核心文件与版本 → 校验/生成配置 → 检查端口 → 启动 Mihomo → 检查进程 → 检查本地 Controller API → 拉取运行状态。
- 退出流程：停止或按策略关闭 Mihomo → 恢复系统代理原状态 → 清理应用创建的临时资源 → 记录退出日志。
- Controller 默认只监听 `127.0.0.1`，使用随机 Secret；禁止暴露到局域网或公网。
- 建议默认端口：HTTP `7890`、SOCKS `7891`、Mixed `7893`、Controller `9090`。端口可修改，启动前必须检查冲突并给出可读错误。
- Mihomo 配置文件由应用生成和管理；不得直接破坏用户导入的原始订阅配置。
- Mihomo 的运行时状态以其 API 为准；SQLite 仅保存业务元数据和用户设置，不重复持久化大量实时连接数据。
- 对 `dialer-proxy` 等链式代理能力必须先通过实际 Mihomo 版本验证，再实现 UI 和配置生成；不得仅保存链路表单而未真正生效。

## 4. 核心功能模块

### 4.1 Dashboard（仪表盘）

展示：
- Mihomo 核心运行状态、版本和运行时长。
- 当前代理模式、当前节点/代理组。
- 系统代理和 TUN 状态。
- 当前出口 IP（由真实检测请求获取，并显示检测状态）。
- 实时上行/下行速率、累计流量。
- 最近操作记录、核心日志摘要。
- 快捷启动、停止、切换模式和打开设置。

所有运行数据应来自 Mihomo API 或真实网络检测。开发阶段若使用 DEMO 数据，必须显著标记为演示数据。

### 4.2 Proxies（代理）

- 展示节点名称、协议、服务器、端口、延迟、可用状态。
- 搜索、筛选、排序和批量延迟测试。
- 节点切换、代理组展开和策略切换。
- 支持自动选择/故障转移等 Mihomo 代理组策略。
- 延迟测试必须发起真实请求，展示超时/失败状态，不得伪造延迟。

### 4.3 Profiles（配置/订阅）

- 支持远程订阅 URL 和本地 YAML 导入。
- 配置重命名、更新、删除、启用/停用、自动更新和更新时间展示。
- 更新失败时展示原因；支持配置备份和恢复、配置版本记录。
- 明确区分原始订阅、用户自定义配置和最终运行配置。
- 不得在订阅更新时覆盖用户自定义规则；采用可追踪的合并/覆写机制。
- 对 YAML 做格式校验，并在应用配置前备份当前可用配置。

### 4.4 Rules（规则）

支持规则类型：
- `DOMAIN`
- `DOMAIN-SUFFIX`
- `DOMAIN-KEYWORD`
- `IP-CIDR`
- `IP-CIDR6`
- `GEOIP`
- `PROCESS-NAME`
- `PROCESS-PATH`（以 Mihomo 实际支持情况为准）
- `MATCH`

功能：新增、编辑、删除、启停、排序、策略选择、导入、导出、配置校验。

规则示例（作为可配置示例，不作为不可更改的硬编码默认值）：

```yaml
- DOMAIN-SUFFIX,chatgpt.com,PROXY
- DOMAIN-SUFFIX,openai.com,PROXY
- DOMAIN-SUFFIX,oaistatic.com,PROXY
- DOMAIN-SUFFIX,oaiusercontent.com,PROXY
- DOMAIN-SUFFIX,openaiapi.com,PROXY
- DOMAIN-SUFFIX,codex-cloud-environments.com,PROXY
- DOMAIN-SUFFIX,codex-cloud-backend.com,PROXY
- GEOIP,CN,DIRECT
```

未知流量的最终策略由用户配置，不得擅自硬编码为 DIRECT 或 PROXY。

### 4.5 Chain Proxy（链式代理）

作为产品特色模块，支持：
- 创建、编辑、删除链路。
- 添加上游代理、选择出口节点、调整链路顺序。
- 启用/停用链路，配置链路应用范围。
- 链路连通性测试、DNS/TCP/TLS 检测和出口 IP 检测。
- 展示每一跳状态、失败原因和诊断日志。

技术要求：
- 使用 Mihomo 当前版本实际支持的代理链能力（例如经验证可用的 `dialer-proxy` 配置）。
- 先编写最小实验配置验证多跳链路，再抽象为正式配置模型。
- 分别验证 TCP、UDP、DNS、TLS 和不同代理协议的兼容性。
- 必须通过出口 IP 或其他独立方式验证链路真实生效。

### 4.6 Connections（连接）

通过 Mihomo Connections API 展示：
- 来源地址、目标域名/IP/端口。
- 进程信息（若系统和核心能够提供）。
- 命中规则、使用的代理/策略组。
- 上下行流量、连接时间和连接状态。
- 支持关闭指定连接、搜索和筛选。

实时连接信息不应无必要地长期写入 SQLite。

### 4.7 Logs（日志）

- 核心日志、应用日志、错误日志和系统操作日志。
- 级别筛选、关键词搜索、自动刷新、清空和导出。
- 日志记录关键操作及失败原因。
- 订阅凭据、代理密码、Secret、敏感 URL 参数等必须脱敏。

### 4.8 Settings（设置）

**基础设置**：开机启动、关闭行为、最小化到托盘、主题、语言。

**代理设置**：HTTP/SOCKS/Mixed 端口、系统代理开关、TUN 开关、代理模式。

**核心设置**：Mihomo 版本、核心路径、更新、配置路径、Controller 设置、日志等级。

**网络设置**：DNS、Fake-IP、相关网络诊断。

**数据与维护**：数据目录、备份恢复、重置、诊断信息导出。

## 5. Windows 系统集成

### 5.1 系统代理

- 支持启用/关闭 Windows 系统代理并设置地址和端口。
- 能检查当前系统代理状态。
- 启用前记录原始设置，关闭或退出时按安全策略恢复。
- 不得未经用户授权覆盖其他软件设置；检测到外部修改时应提示并避免盲目覆盖。

### 5.2 TUN

- 支持启停 TUN、权限检查、Wintun 依赖检查和错误提示。
- 提供网络恢复与故障诊断能力。
- 不要让整个 UI 长期以管理员权限运行；采用明确授权、最小权限和必要时受限服务的方式。
- TUN 失败或应用异常退出时，应尽可能恢复网络状态，并提供可操作的修复提示。

### 5.3 系统托盘

- 显示/隐藏主窗口。
- 启用/禁用代理。
- 显示核心状态。
- 退出应用并执行清理流程。

## 6. 数据库设计

SQLite 使用 UUID 主键、Unix 时间戳、外键、索引、事务和版本迁移。敏感凭据不得明文保存在数据库中；使用 Windows DPAPI 或 Credential Manager 保存秘密，SQLite 只保存凭据引用。

建议业务表：

| 表名 | 用途 | 关键字段建议 |
|---|---|---|
| `app_settings` | 应用设置 | `id`, `key`, `value_json`, `updated_at` |
| `profiles` | 订阅/配置元数据 | `id`, `name`, `source_type`, `source_url`, `file_path`, `enabled`, `auto_update_interval`, `updated_at`, `created_at` |
| `proxy_nodes` | 节点索引/元数据 | `id`, `profile_id`, `name`, `type`, `server`, `port`, `mihomo_node_name`, `created_at` |
| `proxy_groups` | 代理组元数据 | `id`, `profile_id`, `name`, `type`, `created_at` |
| `routing_rules` | 用户规则 | `id`, `rule_type`, `payload`, `policy`, `enabled`, `sort_order`, `created_at`, `updated_at` |
| `chain_configs` | 链式代理配置 | `id`, `name`, `enabled`, `config_json`, `created_at`, `updated_at` |
| `process_rules` | 进程分流规则 | `id`, `process_name`, `process_path`, `policy`, `enabled`, `sort_order` |
| `traffic_stats` | 流量统计汇总 | `id`, `period_start`, `period_type`, `upload_bytes`, `download_bytes` |
| `operation_logs` | 操作日志 | `id`, `level`, `action`, `message`, `metadata_json`, `created_at` |

约束：
- `profiles` 与节点/代理组等数据建立必要外键和索引。
- 对配置更新、规则变更和重要设置使用事务。
- 节点协议细节仍以 Mihomo 配置为准，数据库只保存索引/元数据，避免维护两份冲突的运行配置。
- 运行时连接列表不作为长期业务数据存储。
- 数据库结构变更必须通过 migration 管理。

## 7. 项目目录结构

```text
LanBridge/
├─ AGENTS.md
├─ PROJECT_SPEC.md
├─ README.md
├─ package.json
├─ pnpm-lock.yaml
├─ vite.config.ts
├─ src/
│  ├─ app/
│  ├─ components/
│  │  ├─ ui/
│  │  ├─ layout/
│  │  ├─ common/
│  │  └─ charts/
│  ├─ features/
│  │  ├─ dashboard/
│  │  ├─ proxies/
│  │  ├─ profiles/
│  │  ├─ rules/
│  │  ├─ chains/
│  │  ├─ connections/
│  │  ├─ logs/
│  │  └─ settings/
│  ├─ hooks/
│  ├─ stores/
│  ├─ services/
│  ├─ types/
│  └─ utils/
└─ src-tauri/
   ├─ binaries/
   ├─ capabilities/
   ├─ migrations/
   ├─ src/
   │  ├─ commands/
   │  ├─ core/
   │  ├─ mihomo/
   │  ├─ system/
   │  ├─ chain/
   │  ├─ database/
   │  ├─ security/
   │  └─ models/
   └─ tauri.conf.json

.agent/
├─ project.md
├─ architecture.md
├─ decisions.md
├─ current-task.md
├─ completed.md
├─ issues.md
└─ tasks/
```

## 8. UI/UX 规范

- 默认深色主题，同时支持浅色主题。
- 视觉方向：专业、现代、简洁；参考 Clash Verge Rev、Linear、Raycast、Vercel Dashboard 的信息层级和交互效率，不照搬品牌资产。
- 使用 shadcn/ui `new-york` 风格、neutral 基础色、蓝色强调色和 Lucide 图标。
- 主框架：左侧导航栏 + 顶部状态栏 + 主内容区。
- 统一圆角、间距、字体层级、状态颜色和交互反馈。
- 所有异步操作必须提供加载、成功、失败和空状态。
- 高风险操作（删除配置、重置、关闭连接、修改 TUN/系统代理）需要清晰确认和错误恢复提示。

## 9. 开发阶段与验收

### P0：工程初始化

任务：
- 初始化 Tauri 2 + React 19 + TypeScript + Vite。
- 配置 Tailwind、shadcn/ui 和 Lucide。
- 建立目录结构、路由、主布局和基础页面占位。
- 建立 Rust 模块边界和基础 Tauri Commands。
- 建立 `AGENTS.md`、`.agent` 文档和项目说明。

验收：
- `pnpm install` 成功。
- `pnpm tauri dev` 能启动桌面窗口。
- 页面路由和主布局可用。
- Rust 工程可编译。
- 前端生产构建成功。

### P1：Mihomo 核心集成

任务：集成 Sidecar、核心版本检查、启动/停止、状态查询、Controller API、端口冲突检查和日志。

验收：应用能够真实启动/停止 Mihomo，能查询核心状态和版本；异常退出有错误记录。

### P2：基础代理功能

任务：订阅/本地配置导入、配置更新、节点列表、节点切换、代理组、真实延迟测试、系统代理管理。

验收：导入真实配置后能切换节点，通过系统代理访问网络；订阅更新不会破坏用户自定义配置。

### P3：专业功能

任务：规则管理、DNS、TUN、进程分流、开机启动、托盘、备份恢复。

验收：域名规则和进程规则真实生效；系统代理/TUN 状态可验证；退出后系统网络状态可恢复。

### P4：特色功能

任务：链式代理、多级链路、链路诊断、出口 IP 检测、DNS 诊断、连接监控、流量统计。

验收：链式代理真实生效并能验证出口 IP；连接列表来自 Mihomo API；流量数据有真实来源。

### P5：发布与稳定性

任务：Windows 安装包、图标、版本信息、自动更新、崩溃日志、配置迁移、安全审查、Windows 10/11 测试。

验收：安装、运行、升级、卸载流程完整；升级保留用户配置；卸载/退出不会留下错误系统代理状态或残留核心进程。

## 10. Agent 开发规范

### 10.1 上下文加载

每次任务默认只加载：
- `AGENTS.md`
- `.agent/project.md`
- `.agent/current-task.md`
- 当前任务直接相关的模块文档和代码

历史任务和长文档按需检索，不得默认将全部历史对话、全部日志和全部代码重复塞入每次请求。

### 10.2 任务执行规则

- 每次只执行一个明确任务，任务说明包含编号、名称、目标、修改范围、实施方案、验收标准和测试命令。
- 修改代码前先检查真实项目结构和相关实现，不得根据摘要臆测代码。
- 避免无关重构和超出任务范围的功能。
- 不虚构 Mihomo API、Tauri API 或依赖能力；不确定时先查阅当前版本文档并做最小验证。
- 不得使用与项目运行环境不兼容的依赖版本。
- 不得用模拟数据冒充真实功能；如确需占位，必须明确标记 TODO/DEMO。
- 完成后更新 `.agent/current-task.md`、`.agent/completed.md`、`.agent/issues.md`；有架构或技术决策变化时更新 `architecture.md`、`decisions.md`。
- 上下文压缩时记录当前代码状态、已完成内容、未完成事项、关键决策和下一步；摘要不能代替对真实代码的检查。

### 10.3 质量要求

- TypeScript 开启严格模式。
- Rust 代码通过 `cargo check`。
- 前端通过生产构建。
- 核心逻辑提供必要测试。
- 对系统代理/TUN 实现恢复与异常处理。
- 日志和错误信息不得泄露订阅凭据、Secret 或代理密码。

## 11. 安全与可靠性要求

- Mihomo Controller 仅监听 localhost，使用随机 Secret，不允许局域网访问。
- Tauri IPC 采用最小权限能力配置。
- 前端不得任意执行系统命令；命令执行必须由 Rust 后端提供白名单化接口。
- 凭据使用 DPAPI 或 Credential Manager；数据库只存安全引用。
- 日志对 URL 参数、令牌、密码、Secret 脱敏。
- 不以管理员权限长期运行整个桌面 UI。
- 核心更新需校验来源/完整性，避免执行未验证二进制。
- 启动、崩溃、退出、卸载时均需考虑系统代理恢复和 Mihomo 进程清理。
- 重要配置变更前备份；配置校验失败时保留上一个可用版本。

## 12. 发布验收清单

- [ ] 可独立安装，不依赖用户本机安装 Node.js。
- [ ] Mihomo 核心可真实启动和停止。
- [ ] 可导入并更新订阅。
- [ ] 可切换节点和代理组。
- [ ] 延迟测试来自真实网络请求。
- [ ] 系统代理可启用、关闭并正确恢复。
- [ ] TUN 可启停，失败后有恢复指引。
- [ ] 规则真实生效。
- [ ] 进程分流真实生效（以核心和系统实际支持能力为准）。
- [ ] 链式代理可验证真实出口。
- [ ] 连接监控来自真实 Mihomo API。
- [ ] 配置备份和恢复可用。
- [ ] 应用退出后无残留错误系统代理状态和核心进程。
- [ ] 升级后保留用户配置。
- [ ] 日志、数据库和 IPC 满足安全要求。

## 13. 当前立即执行任务：P0

**Agent 当前只执行 P0，不得提前实现 P1–P5。**

执行步骤：
1. 检查当前 Windows 开发环境、Node.js、pnpm、Rust、Tauri CLI 和系统依赖。
2. 初始化 Tauri 2 + React 19 + TypeScript + Vite 工程。
3. 配置 Tailwind、shadcn/ui（new-york）和 Lucide。
4. 建立项目目录、基础路由、侧边栏、顶部状态栏和主内容布局。
5. 建立 Rust 模块目录和最小可编译骨架。
6. 创建并填写 `AGENTS.md`、`.agent/project.md`、`.agent/architecture.md`、`.agent/decisions.md`、`.agent/current-task.md`、`.agent/completed.md`、`.agent/issues.md`。
7. 执行前端构建、Rust 检查和桌面开发启动测试。
8. 汇报环境、文件变更、执行命令、测试结果、未解决问题；P0 完成后等待下一条任务。

如遇到需要用户提供的凭据、管理员授权或明确批准的系统操作，必须暂停并说明，不得假装已经完成。

---

**项目第一里程碑：** 双击启动 LanBridge 后，能够稳定运行并管理 Mihomo，真实控制 Windows 代理设置；之后再逐步扩展专业规则、TUN 和链式代理能力。
