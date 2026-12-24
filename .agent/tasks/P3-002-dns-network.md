# P3-002 DNS 与 Fake-IP 设置

- 阶段：P3 专业功能 · 第 2 项
- 依赖：P2-002（`custom/override.yaml` 三层合并、真实 `mihomo -t` 校验、备份替换）、P2-004（核心生命周期）、P3-001（规则物化 `override.yaml` 的 `rules` 段，需与 `dns` 段共存互不覆盖）
- 目标：用户在设置页「网络设置 · DNS 与 Fake-IP」编辑并保存 DNS 覆写（`enhanced-mode` / `listen` / `nameserver` / `default-nameserver` / `fallback` / `fake-ip-range` / `fake-ip-filter` / `nameserver-policy` / `ipv6`），关闭覆写时恢复使用订阅或内核默认 DNS；覆写仅当经真实 `mihomo -t` 校验通过后写入 `custom/override.yaml` 的 `dns` 段并备份替换 `config.yaml`，核心运行中提示重启核心；DNS 诊断属于 P4，不在本任务。

## 实测依据（真实 Mihomo v1.19.35）

- 在 `dns` 段启用 `enable: true` 时，若 `fallback` 非空且 `fallback-filter.geoip` 为默认 `true`，`mihomo -t` 会尝试联网下载 `geoip.metadb`（离线约 10–20 s 后失败，与 I-015 同源）。显式写入 `fallback-filter.geoip: false` 后 `mihomo -t` 约 4 ms 通过（`fallback` 仍生效，保留基于 `ipcidr` 等其它 fallback-filter 行为）。
- `nameserver-policy` 键为 `geosite:...` 时会触发 `GeoSite.dat` 联网下载（离线失败）→ 本任务策略键仅支持域名模式（`example.com`、`+.example.com`、`*.example.com`），明确拒绝 `geosite:` / `rule-set:` 并给出可读原因。
- 真实启动核心并配置 `listen: 127.0.0.1:1053` 后，核心同时监听 UDP / TCP DNS（日志 `DNS server(UDP) listening at: 127.0.0.1:1053`）。
  - `enhanced-mode: redir-host`：向 1053 查询普通域名由 `nameserver` / `fallback` 上游解析；`nameserver-policy` 命中的域名仅走策略服务器并返回策略服务器地址。
  - `enhanced-mode: fake-ip`：向 1053 查询返回 `fake-ip-range` 内地址（如 `198.18.0.4`），不立即请求上游。
- `mihomo -t` 接受 `enhanced-mode` 为 `fake-ip` / `redir-host` / `normal`；接受 `udp://`、`tcp://`、`tls://`、`https://`、`quic://`、`system`、`system://`、`dhcp://`、`rcode://` 等服务器写法；对 `fake-ip-range` 非法值、「`nameserver-policy` 空域名」报真实解析错误（用于应用层校验与失败回滚测试）。
- `listen` 若写成 `0.0.0.0:1053` 会被核心接受但会监听所有网卡；本应用出于最小暴露原则仅允许 `127.0.0.1:<port>`（回环）。

## 范围

- 领域模块 `src-tauri/src/dns/`：
  - `validate.rs`（纯函数）：
    - `enhanced-mode` 仅 `fake-ip` / `redir-host` / `normal`；
    - `listen` 仅 `127.0.0.1:<1-65535>`；
    - 服务器列表（`nameserver` 启用时必填 1–32、`default-nameserver` 0–16、`fallback` 0–32）：单条 ≤256 字符、无空白 / 控制字符 / 逗号 / 引号，支持带 scheme 的 `udp:// / tcp:// / tls:// / https:// / quic:// / system:// / dhcp:// / rcode://`（scheme 后非空）或裸 `IPv4[:port]` / `[IPv6][:port]` / `system`；可选 `#hint` 尾部；
    - `fake-ip-range` 必填合法 IPv4 CIDR（`/1`–`/32`，不强制主机位归零，兼容默认 `198.18.0.1/16`）；
    - `fake-ip-filter` 0–200 项，每项 ≤256 字符，无空白 / 控制字符 / 逗号；
    - `nameserver-policy` 0–200 条：域名键 ≤256、仅域名模式字符（字母数字 `- . _`，可带 `+.` / `*.` / 前导 `.`），大小写不敏感去重，拒绝 `geosite:` / `rule-set:`；每键 1–8 个服务器；
    - 所有文本字段拒绝控制字符 / 换行；超限返回可读中文错误；
    - `normalize` 去首尾空白、去空行项、小写 `enhanced-mode` 与域名键、保留用户顺序。
  - `service.rs`：
    - 与规则共用进程内互斥锁（`profiles::service::override_lock`，重构 `rules/service.rs` 使用同一锁），避免并发读改写 `override.yaml` 丢键；
    - `get_dns_state`：读取 `override.yaml` 的 `dns` 段解析 `DnsSettings`（未配置返回默认表单值并标记 `overrideEnabled=false`）；返回当前启用配置名、订阅原文是否自带 `dns` 键、核心运行状态、`restartRequired`（与规则状态同口径：核心运行且期望合成 ≠ 现有 `config.yaml` 或 `config.yaml` mtime 晚于启动）；
    - `save_dns_settings`（含 `overrideEnabled` 或仅保存启用，另设 `clear_dns_override`）：读取现有 `override.yaml` → 保留 `rules` 与其它顶层键 → 替换 / 移除 `dns` 段 → 合成候选 → 真实 `mihomo -t`（内容未变化则跳过）→ 原子写 `override.yaml` → 备份并原子替换 `config.yaml`；失败回滚覆写文件、清理候选，旧运行配置不变；
    - 物化 `dns` 段（覆盖表单字段并保留现有 `dns` 中不由表单管理的未知子键，如 `hosts` / `respect-rules` / `proxy-server-nameserver`）：`enable: true`、`listen`、`ipv6`、`enhanced-mode`、`fake-ip-range`、`fake-ip-filter`（非空时）、`default-nameserver`（非空时）、`nameserver`、`fallback`（非空时）、`nameserver-policy`（非空时，值统一为列表）、`fallback-filter.geoip: false`（保留其它 fallback-filter 键）；
    - 关闭覆写：移除 `dns` 段，`override.yaml` 无剩余键时删除文件；无启用配置时仍通过 `override.yaml` 生效（复用 P3-001 的 `disable_profile` / `delete_profile` / `startup reconcile` 保留覆写层语义）。
- 模型 `models/dns.rs`：`DnsPolicyEntry { domain, servers }`、`DnsSettings`、`DnsState { overrideEnabled, settings, activeProfileName, subscriptionDnsPresent, coreRunning, restartRequired, updatedAtMs }`、`DnsSaveResult { state, runtimeConfigChanged, restartRequired }`（camelCase）。
- 错误：`AppError::Dns(String)`（「DNS 错误：…」），配置层错误映射为 DNS 错误。
- 命令（`commands/dns.rs`，注册于 `lib.rs`）：`get_dns_state`、`save_dns_settings(settings: DnsSettings)`、`clear_dns_override`。
- 前端：
  - `types/dns.ts`、`services/tauri.ts` 3 个函数、`hooks/use-dns.ts`（状态 8 s 轮询、保存 / 关闭 mutation `onSettled` invalidate）；
  - `features/settings/DnsSettingsSection.tsx`：设置页「网络设置 · DNS 与 Fake-IP」区块 —— 来源徽标（DNS 覆写生效 / 跟随订阅 DNS / 内核默认）、覆写开关、模式选择、监听地址、IPv6、Fake-IP 网段、默认 DNS / Nameserver / Fallback（每行一个）、Fake-IP 过滤（每行一个）、Nameserver 策略动态行（域名 + 服务器列表 + 添加 / 删除）、保存按钮、关闭覆写（仅当前生效时）、成功 / 失败提示、需重启核心横幅与「重启核心」按钮、说明（回环监听、`fallback-filter.geoip: false` 与 GEOIP 限制）；表单值仅在当前覆写生效或用户编辑时初始化；
  - `SettingsPage.tsx`：接入区块，更新页头描述 / 徽标与「未开放」占位列表（移除网络设置项，保留基础 / 代理核心 / 数据维护）；`nav-items.ts` 设置页描述更新。
- 文档与测试：单测（校验、物化、真实 `mihomo -t`、保存 / 关闭、与 `rules` 共存、失败回滚、无启用配置）、桌面端 + CDP 端到端（真实核心 + 本地 DNS UDP 桩：UI 保存 → `-t` → 重启 → 1053 真实查询验证 redir-host / policy / fake-ip → 与规则共存 → 失败安全 → 关闭覆写 → 持久化）；更新 `.agent` 文档并提交推送。

## 非目标

- DNS 诊断（延迟 / 污染 / 出口解析对比）属 P4。
- `geosite:` / `rule-set:` 形式的策略键、`fallback-filter` 表单编辑、DNS over 代理服务器链（`proxy-server-nameserver` 等仅可经手写 `override.yaml` 未知键保留）。
- geodata（`geoip.metadb` / `geosite.dat`）预置或在线更新（仍为 I-015）。

## 验收标准

- 设置页可保存 / 关闭 DNS 覆写；保存仅经真实 `mihomo -t` 校验通过后写入 `override.yaml` 的 `dns` 段，保留 `rules` 与其它键；运行配置备份替换并按需提示重启核心。
- 核心运行中保存后 `restartRequired=true`，重启核心后真实 DNS 行为改变（`127.0.0.1:1053` 可查询：redir-host 返回上游桩地址、`nameserver-policy` 命中的域名走策略上游、fake-ip 返回 `fake-ip-range` 内地址）。
- 非法配置（非法监听地址、非法服务器、空 nameserver、`geosite:` 策略、超限、非法 CIDR 等）返回可读中文错误；校验或文件失败时数据库无关、`override.yaml` / `config.yaml` 保持不变。
- 关闭覆写后 `dns` 段移除、`rules` 保留、运行配置恢复为订阅 / 内核默认 DNS；重启应用后覆写与规则均持久化；无启用配置时覆写仍生效。
- `pnpm typecheck`、`pnpm build`、`cargo check --lib`（0 warning）、`cargo test --lib` 通过；桌面端端到端通过；全程不改动本机系统代理原值。

## 实际结果（2026-12-24）

- **Rust**：
  - 新增 `models/dns.rs`（`DnsPolicyEntry`、`DnsSettings`、`DnsState`、`DnsSaveResult`，camelCase；`Default` = `fake-ip` / `127.0.0.1:1053` / `198.18.0.1/16`、`nameserver` 为空）。
  - 新增 `dns/validate.rs`：`enhanced-mode` 仅 `fake-ip / redir-host / normal`；`listen` 仅 `127.0.0.1:<1-65535>`；服务器列表 1–32 / 0–16 / 0–32、单条 ≤256、支持 `udp:// tcp:// tls:// https:// quic:// system:// dhcp:// rcode://`（`system://` 可无后续地址）与裸 IPv4[:port] / [IPv6][:port] / `system`，支持 `#hint`，`default-nameserver` 仅 `IP[:port]`；`fake-ip-range` 必填 IPv4 CIDR `/1–/32`；`fake-ip-filter` ≤200 项；`nameserver-policy` ≤200 条、域名模式（支持 `+.` / `*.` / 前导 `.`，大小写不敏感去重，拒绝 `geosite:` / `rule-set:`）、每键 1–8 服务器；去首尾空白与空行项，超限 / 非法字符返回可读中文错误。
  - 新增 `dns/service.rs`：与规则共用 `profiles::service::override_lock()`（`rules/service.rs` 重构复用，删除本地锁）；`get_dns_state` 解析 `override.yaml` `dns` 段并返回来源 / 设置 / `activeProfileName` / `subscriptionDnsPresent` / `coreRunning` / `restartRequired`；`save_dns_settings` / `clear_dns_override` 共用 `commit_dns`：校验 → 合成候选 → 仅当与现有 `config.yaml` 不同才执行真实 `mihomo -t`（`config.yaml.candidate`）→ 原子写 `override.yaml`（保留 `rules` 与其它顶层键）→ 安装候选（备份并替换 `config.yaml`）；失败回滚覆写 / 清理候选；`dns_value` 写 `enable: true`、`listen`、`ipv6`、`enhanced-mode`、`fake-ip-range`、`fake-ip-filter` / `default-nameserver` / `fallback` / `nameserver-policy`（非空时）、`fallback-filter.geoip: false`（保留其它 fallback-filter 与 dns 未知子键）；无启用配置时仍通过覆写层生效；关闭覆写仅移除 `dns` 段，无剩余键删除文件。
  - `AppError::Dns(String)`（「DNS 错误：…」）；`commands/dns.rs` 3 命令；`models/mod.rs`、`commands/mod.rs`、`lib.rs`（`mod dns`、3 命令注册、文件头说明）接入。
- **前端**：`types/dns.ts`、`services/tauri.ts`（`getDnsState` / `saveDnsSettings` / `clearDnsOverride`）、`hooks/use-dns.ts`（`["dns","state"]` 8 s 轮询，保存 / 关闭 mutation `onSettled` invalidate）、`features/settings/DnsSettingsSection.tsx`（来源徽标、启用覆写开关意向、模式 / 监听 / IPv6 / Fake-IP 网段、默认 DNS / Nameserver / Fallback / Fake-IP 过滤文本域、Nameserver 策略动态行、保存 / 关闭覆写、成功与错误提示、需重启横幅 + 「重启核心」、说明；未编辑时跟随后端状态、编辑中不覆盖；`aria-label` 覆盖全部操作与字段）、`SettingsPage.tsx` 接入并移除「网络设置」占位、`nav-items.ts` 更新设置页描述。
- **验证**：
  - `cargo check --lib`：0 warning；`cargo test --lib`：**153 passed / 0 failed**（新增 11 项：`models::dns` 2、`dns::validate` 4、`dns::service` 5，含真实 `mihomo -t` 成功 / 失败回滚、与 `rules` 共存、无启用配置 + 未知子键保留、订阅 DNS 检测）。
  - `pnpm typecheck`、`pnpm build`：通过。
  - 桌面会话 + CDP 真实核心 + 本地 UDP DNS 桩端到端 **30 / 30 通过**、0 控制台错误、截图 01–06（`E:/WorkBuddy/2026-12-22-16-51-19/p3-002-e2e/results.json`）：UI 保存 redir-host（`default-nameserver` / `nameserver 127.0.0.1:15353` / `fallback 127.0.0.1:15354` / `+.example.com → 127.0.0.1:15355` / `fallback-filter.geoip: false`）→ 真实 `-t` → 备份替换 → 与用户规则双向共存（保存 DNS 不丢 `rules`、增删规则不丢 `dns`）→ 重启核心 → 真实查询 `a.test → 10.10.0.1`、`x.example.com → 10.30.0.3`（仅策略上游 15355 收到查询）→ 切换 fake-ip 重启后 `b.test → 198.18.0.4` 且不请求上游 → 非法监听 / 空 nameserver / `geosite:` 策略可读错误且文件与状态不变 → 注入 `MATCH,GhostPolicy` 触发真实 `-t` 失败回滚 → 关闭覆写移除 `dns` 并保留规则、重启后 1053 不再监听 → 再次保存后正常退出重启应用，覆写与规则均持久化、设置页展示恢复 → 系统代理原值全程未变（最终核对 `127.0.0.1:7897`、无 PAC、无状态文件）。
  - 清理：停止 Vite / 桩进程、删除临时启动器 `src-tauri/examples`、`target/debug/{incremental,build/lanbridge,examples}`、测试数据 `%APPDATA%/com.lanbridge.desktop` 与探测目录 `p3-002-probe`；保留 `p3-002-e2e` 脚本 / 结果 / 截图用于回归。
- **决策 / 备注**：见 D-031（DNS 与规则共用覆写锁与 `override.yaml`、强制 `fallback-filter.geoip: false`、策略键仅域名模式、监听仅回环、表单校验与真实 `-t` 双保险）。未发现新增未解决问题；I-015（geodata 仍缺失，`GEOIP` / `geosite:` 类能力受限）维持。
