# P4-003 · DNS 诊断

- **阶段**：P4 特色功能（第 3 项）
- **状态**：✅ 完成（2026-12-27）；桌面端端到端 **25 / 25 通过、0 控制台错误**；`cargo test --lib` **313 passed / 0 failed**（新增 17 项）；`cargo check --lib` 0 warning；`pnpm typecheck` / `pnpm build` 通过；**69** 命令
- **依赖**：P3-002 DNS 与 Fake-IP 设置（已完成）；P1-004 Controller 客户端；P3-007 诊断导出（不冲突）
- **关联需求**：`PROJECT_SPEC.md` 4.8（网络设置：DNS、Fake-IP、相关网络诊断）；P4 特色功能「DNS 诊断」（经核心 DNS 的域名解析诊断：记录类型、耗时、结果 / 命中策略 / fake-ip；与当前 DNS 覆写联动展示；诊断导出纳入）

## 1. 目标

1. **经核心 DNS 的域名解析诊断**：在设置页「网络设置」提供 DNS 诊断（域名 + 记录类型 A / AAAA / CNAME / TXT / MX / NS），点击后返回真实结果：
   - 解析结果：逐条答案（名称、类型、TTL、数据）、DNS 状态码（NOERROR / NXDOMAIN / SERVFAIL 等可读文本）、解析耗时；
   - 执行方式：主核心运行且就绪时经运行中核心的 Controller `GET /dns/query`（真实运行配置）；主核心未运行时以当前保存配置的 `dns` 段启动独立临时 Mihomo 诊断核心（独立 `-d` 目录 / 回环端口 / 随机 Secret，结束即终止并删除目录）执行查询；不修改 `config.yaml` / `override.yaml` / 数据库；
   - 命中策略：按当前生效 `dns` 配置的 `nameserver-policy` 匹配域名模式（exact / `+.` / `*.`，与 Mihomo 语义一致）给出命中策略（模式 + 服务器列表）或未命中说明；无法静态匹配的模式（`geosite:` / `rule-set:`）明确标注，以实测答案为准；
   - Fake-IP：按生效 `dns` 配置的 `enhanced-mode` / `fake-ip-range` / `fake-ip-filter` 判定本次查询是否会被 Fake-IP 接管（模式、是否命中过滤、原因说明），并**实测**核心 DNS 监听（UDP A 查询）返回的地址是否落在 Fake-IP 网段（运行中核心使用其 `dns.listen`；临时核心使用独立分配的监听端口）；无法实测时给出原因；
   - 失败可读：NXDOMAIN / NODATA / 上游失败 / DNS 未启用 / 核心 Controller 未就绪 / 临时核心启动失败等均返回结构化失败报告与可读原因，不崩溃、不残留进程 / 目录。
2. **与当前 DNS 覆写联动展示**：DNS 诊断卡片实时展示当前 DNS 来源（DNS 覆写生效 / 跟随订阅 DNS / 内核默认 DNS）、生效模式、监听、Fake-IP 网段、策略条数与核心是否加载最新设置（需重启核心时给出警示）；诊断结果附带执行时的配置快照（来源、模式、是否需要重启核心）；DNS 覆写保存 / 关闭或核心状态变化后，界面上的旧诊断结果自动失效清空并提示重新诊断。
3. **诊断导出纳入**：`export_diagnostics` 生成的脱敏报告新增 `[DNS 诊断]` 区块，输出本次会话最近一次 DNS 诊断的摘要（域名、记录类型、时间、执行方式、结果、状态码、耗时、答案、命中策略模式、Fake-IP 判定与实测、失败原因）；未执行过时明确说明。不输出 DNS 服务器地址 / 策略服务器列表 / Secret / 完整配置。

## 2. 真实 Mihomo 前置实验（已完成）

实验脚本：`E:/WorkBuddy/2026-12-22-16-51-19/p4-003-experiment/exp1.mjs`、`exp2.mjs`（真实 Mihomo v1.19.35 + 本地 UDP DNS 桩 stubA 15353 / stubB 15354）。

- **`GET /dns/query?name=<域名>&type=<类型>`**：`dns.enable: true` 时返回 `200` DNS JSON：
  `{"Status":0,"Answer":[{"name":"www.gstatic.com.","type":1,"TTL":30,"data":"10.0.0.1"}],"Question":[{"Name":"www.gstatic.com.","Qtype":1,"Qclass":1}],...}`；
  上游返回 NXDOMAIN 时 `Status` 非 0；DNS 未启用时 `500 {"message":"DNS section is disabled"}`（P4-002 已实测）。
- **`/dns/query` 不走 Fake-IP**：`enhanced-mode: fake-ip` 下对 `www.gstatic.com` / `plain.test` 查询 A 返回真实解析地址（`10.0.0.1`），不返回 `198.18.x.x`。
- **`/dns/query` 遵循 `nameserver-policy`**：`+.policy.test → 127.0.0.1:15354` 时 `a.policy.test` 由 stubB 应答（`10.0.0.2`），其余域名由 stubA 应答（`10.0.0.1`）。
- **`nameserver-policy` 域名模式语义（实测）**：
  - 精确 `exact.test`：仅匹配 `exact.test`（`a.exact.test` 不匹配）；
  - `+.plus.test`：匹配 `plus.test` 与所有层级子域名（`a.plus.test`、`a.b.plus.test` 均匹配）；
  - `*.star.test`：仅匹配单层子域名（`a.star.test` 匹配；`star.test`、`a.b.star.test` 不匹配）。
- **核心 DNS 监听（`dns.listen` UDP）走 Fake-IP**：`enhanced-mode: fake-ip`、`fake-ip-range: 198.18.0.1/16` 下，未命中 `fake-ip-filter` 的 `www.gstatic.com` A 查询返回 `198.18.0.4`（TTL 1）；命中 `fake-ip-filter`（`filtered.test` 命中 `+.filtered.test` / `filtered.test`）返回真实解析地址 `10.0.0.1`；`AAAA` 在 Fake-IP 模式下返回空答案。
- **诊断要点**：Fake-IP 只有在核心 DNS 监听 / TUN 路径才会返回伪地址，`/dns/query` 返回的是真实解析结果；因此诊断需同时展示「真实解析结果（`/dns/query`）」与「Fake-IP 判定 + 经核心 DNS 监听的实测 A 返回」。

## 3. 范围

### 3.1 后端（Rust）

- **模型**（`models/dns.rs` 追加，只读输出、不含 Secret / 凭据）：
  - `DnsDiagSource`（`runningCore` | `tempCore`）
  - `DnsAnswerRecord { name, recordType, ttl?, data }`
  - `DnsPolicyHit { pattern, servers }`
  - `DnsFakeIpInfo { modeEnabled, appliesToQuery, range, filterPattern?, observedIp?, observedInRange, probeChecked, probeError?, note }`
  - `DnsDiagnosisContext { source, overrideEnabled, enhancedMode, listen?, fakeIpRange, coreRunning, restartRequired, note }`
  - `DnsDiagnosisReport { domain, recordType, ok, checkedAtMs, durationMs, queryLatencyMs, dnsStatus?, dnsStatusText, answers, matchedPolicy?, policyNote, fakeIp, context, error?, summary }`
  - `DnsDiagnosisStore { latest }`（`Mutex<Option<DnsDiagnosisReport>>`，会话内最近一次诊断，供诊断导出读取）
- **Controller 客户端**（`mihomo/controller.rs`）：
  - 抽出内部 `fetch_dns_json(name, type)`（URL / 超时 / 非 200 脱敏截断 / 200 JSON 解析）；
  - 新增 `query_dns_records(name, type) -> Result<DnsQueryReply, ControllerError>`：解析 `Status` 与 `Answer[]` 的 `{name, type, TTL, data}`（`data` 脱敏截断，`name` 单行化）；`DnsQueryReply { status, answers: Vec<DnsQueryAnswerRecord> }`；
  - 原有 `query_dns` 复用 `fetch_dns_json`，行为与返回模型保持不变（P4-002 零回归）。
- **输入校验**（`dns/validate.rs` 追加纯函数）：
  - `normalize_diagnosis_input(domain, record_type) -> Result<(String, String), String>`：域名去首尾空白、转小写、去末尾 `.`；仅 ASCII 字母数字 / `-` / `_` / `.`，标签 1–63、总长 ≤ 253，标签不以 `-` 开头结尾；拒绝协议 / 路径 / 端口 / 通配符 / 空白 / 控制字符 / 非 ASCII（提示 Punycode）；记录类型白名单 `A / AAAA / CNAME / TXT / MX / NS`（缺省 `A`）。
- **诊断引擎**（`dns/diagnose.rs`，纯逻辑 + 真实进程 / 网络编排）：
  - 纯函数：`parse_effective_dns(&Value)`（从生效配置 YAML 解析 mode / listen（仅回环）/ fake-ip-range / fake-ip-filter / nameserver-policy / enable）、`match_domain_pattern`（exact / `+.` / `*.` / `.suffix`，不支持的 `geosite:` 等返回 Unsupported）、`match_policy`（按具体度优先：精确 > `*.` > `+.` / 后缀 > 最长后缀）、`ip_in_cidr`、`evaluate_fake_ip`、DNS 报文编码 / 解析（UDP A 查询 + 响应解析含名称压缩指针）、`dns_status_text`、`record_type_name`、`build_temp_dns_config`、`compose_summary`。
  - `diagnose_dns(paths, db, manager, domain, record_type) -> AppResult<DnsDiagnosisReport>`：
    1. 校验输入；
    2. `override_lock()` 内读取：当前启用配置源、`override.yaml` 原文、是否启用 DNS 覆写、当前 `config.yaml` 文本、按 `compose_candidate_with_chains` 生成候选配置文本；读取后立即释放锁；不写任何文件 / 数据库；
    3. 判定执行方式：
       - 主核心运行中：校验 Controller 凭据与回环地址；用运行中核心（`source = runningCore`）；生效 DNS 配置取自实际运行配置（`config.yaml`；若与当前保存候选不一致 / 启动后被修改则 `restartRequired = true`，`note` 明确「运行中核心尚未加载最新 DNS 覆写，本次诊断基于当前运行配置」）；Controller 不可达 / 未就绪返回结构化失败报告；
       - 主核心未运行：生效 DNS 配置取自当前保存候选（`source = tempCore`）；无 `dns` 段或 `enable: false` → 结构化失败「当前配置未启用核心 DNS（未设置 DNS 覆写且订阅未提供 dns 段）」，不启动临时进程；否则写入 `<working_dir>/diag/<uuid>/config.yaml`（仅最小配置 + 复制的 `dns` 段：强制 `enable: true`、替换 `listen` 为 127.0.0.1:<随机回环端口>、独立 controller 端口 / 随机 Secret、`MATCH,DIRECT`），`geodata::ensure_installed`，隐藏窗口启动真实 `mihomo.exe`，轮询 `/version` 就绪（6 s），`Drop` 守卫保证终止进程并删除目录；启动失败读取脱敏日志尾部返回结构化失败；
    4. 查询：`query_dns_records(domain, recordType)`，记录 `queryLatencyMs` / `durationMs`；成功 → 状态文本 + 答案；`Status != 0` → 可读错误（NXDOMAIN「域名不存在」等）；`Status == 0` 且无答案 → NODATA 说明；Controller 错误（超时 / DNS disabled / 上游失败）→ 脱敏可读 `error`；
    5. 命中策略：`match_policy(&effective.nameserver_policy, domain)`；
    6. Fake-IP：静态判定 + 实测 A 查询经核心 DNS 监听（UDP，2 s 超时）：`observedIp` / `observedInRange` / `probeChecked` / `probeError`；
    7. 汇总 `ok = 查询成功（Status 0 且有答案）`；`summary` 人类可读结论；返回并写入 `DnsDiagnosisStore`；
    8. 临时核心停止并删除目录（日志记录清理结果）；不修改 `config.yaml` / `override.yaml` / 数据库，不影响运行中主核心。
  - 安全：日志 / 错误 / 返回值不含 Secret、节点凭据或完整配置；控制器错误脱敏截断；临时目录仅回环端口。
- **命令**（`commands/dns.rs` + `lib.rs`，共 68 → 69 命令）：
  - `diagnose_dns(domain: String, recordType: Option<String>) -> AppResult<DnsDiagnosisReport>`（async；写 `DnsDiagnosisStore`）
  - `DnsDiagnosisStore` 通过 `app.manage` 注册（`lib.rs`）
- **诊断导出**（`maintenance/diagnostics.rs`）：
  - `DiagnosticsInput` 追加 `dns_diagnosis: Option<DnsDiagnosisReport>`；`export_diagnostics` 从 `DnsDiagnosisStore` 读取最近一次；
  - `render_diagnostics` 在 `[DNS 摘要]` 后新增 `[DNS 诊断]` 区块（未执行 / 最近一次结果各字段，答案与错误脱敏截断，**不输出策略服务器与 DNS 服务器地址**）；同步更新隐私说明与格式版本说明（如涉及）。
- **纯函数单元测试**：
  - 域名 / 记录类型输入校验（合法、大小写与末尾点、空、协议 / 路径、下划线、非法字符、超长、非法类型）；
  - `match_domain_pattern` / `match_policy`（exact / `+.` / `*.` / 优先顺序 / 不支持模式）；
  - `parse_effective_dns`（默认值、非回环 listen 忽略、policy 字符串 / 列表归一）；
  - `ip_in_cidr` / `evaluate_fake_ip`（fake-ip 未过滤、命中 fake-ip-filter、redir-host、非 A 记录）；
  - DNS 报文编码与响应解析（A 答案、NXDOMAIN 空答案、名称压缩指针、截断报文不 panic）；
  - `build_temp_dns_config`（仅 dns 段 + listen 替换 + 回环 controller + enable）；
  - `record_type_name` / `dns_status_text`；
  - `parse_dns_query_reply`（控制器响应 JSON → 状态 + 答案）；
  - `render_diagnostics` 的 `[DNS 诊断]` 区块（未执行 / 成功报告含字段且不含策略服务器 sentinel）。

### 3.2 前端（React + TS）

- `types/dns.ts`：诊断与 Fake-IP 相关类型（与 Rust 序列化一一对应）。
- `services/tauri.ts`：`diagnoseDns(domain, recordType)`。
- `hooks/use-dns.ts`：`useDiagnoseDns()`（mutation；成功 / 失败由组件展示结果或错误）；DNS 覆写保存 / 关闭后（`onSettled`）额外失效诊断相关缓存（如有）。
- `features/settings/DnsDiagnosisSection.tsx`（新增）：
  - 卡片标题「网络设置 · DNS 诊断」；顶部联动区实时展示 `useDnsState()`：来源徽标（DNS 覆写生效 / 跟随订阅 DNS / 内核默认 DNS）、当前模式、监听、Fake-IP 网段、策略条数、核心状态、需重启核心警示；
  - 表单：域名输入（`dns-diag-domain`）、记录类型选择（`dns-diag-type`）、开始诊断按钮（`dns-diag-run`）；loading / 错误 / 空态 / 结果态；
  - 结果区：总体徽标（解析成功 / 解析失败）、`dns-diag-summary`、状态码与耗时与时间、执行方式与配置快照徽标（运行中核心 / 临时诊断核心；当前模式；需重启提示）、答案列表（类型 / TTL / 数据）、命中策略（模式 + 服务器列表或未命中说明 + `policyNote`）、Fake-IP 判定（模式 / 是否接管 / 命中过滤模式 / 实测 IP 是否落在网段 / 说明）、失败原因；
  - 配置联动：DNS 状态（覆写开关 / 设置内容 / 需重启 / 核心运行状态）变化时自动清空旧结果并提示「DNS 设置或核心状态已变化，请重新诊断」；
  - 相关 `data-testid`：`dns-diag-overview`、`dns-diag-overview-source`、`dns-diag-overview-mode`、`dns-diag-overview-restart`、`dns-diag-domain`、`dns-diag-type`、`dns-diag-run`、`dns-diag-error`、`dns-diag-result`、`dns-diag-badge`、`dns-diag-summary`、`dns-diag-meta`、`dns-diag-status`、`dns-diag-latency`、`dns-diag-source`、`dns-diag-answers`、`dns-diag-answer-<n>`、`dns-diag-policy`、`dns-diag-policy-note`、`dns-diag-fakeip`、`dns-diag-fakeip-note`、`dns-diag-stale`、`dns-diag-context-note`。
- `features/settings/SettingsPage.tsx`：在 `DnsSettingsSection` 之后接入 `DnsDiagnosisSection`；更新页面描述 / 徽标（加入 P4 · DNS 诊断）。
- 相关非目标：不改 DNS 覆写保存 / 校验逻辑（P3-002 零回归）。

### 3.3 非目标

- P4-004 连接监控、P4-005 流量统计；
- 不新增设置项 / 不新增依赖 / 不新增 capabilities；
- 不做 DNS 泄露检测、DoH / DoT 证书校验、TUN 路径抓包等扩展诊断；
- 不持久化 DNS 诊断历史（仅会话内最近一次，供诊断导出）。

## 4. 安全与一致性约束

- 诊断只读配置源与数据库，不写 `config.yaml` / `override.yaml` / 数据库；临时核心使用独立 `-d` 目录、回环随机端口与随机 Secret，`Drop` 保证清理。
- 运行中核心诊断不重启、不修改核心进程 / 配置 / 端口；Fake-IP 实测仅向回环 `dns.listen` 发送一次 UDP A 查询（只读查询，会分配一次 Fake-IP 映射，属正常核心行为）。
- 返回值 / 错误 / 诊断导出不含 Secret、节点凭据、DNS 服务器地址明细（UI 诊断卡片可按当前覆写展示用户自己的策略服务器，诊断导出不输出）。
- 外部请求仅限回环 Controller 与回环 DNS 监听，不访问公网。
- 复用 `override_lock()` 读取配置快照后立即释放，耗时查询不在锁内。

## 5. 验收标准

- [x] 设置页「DNS 诊断」可对任意合法域名与记录类型执行诊断：答案（类型 / TTL / 数据）、状态码、耗时均来自真实核心 `/dns/query`；Fake-IP 判定与实测来自生效配置与真实核心 DNS 监听；命中策略与生效 `nameserver-policy` 一致。
- [x] 主核心运行时经运行中核心诊断（不启临时进程、不影响主核心与运行配置）；主核心停止时经独立临时诊断核心诊断（结束无残留进程 / 端口 / 目录）。
- [x] 命中 `nameserver-policy`（实测由策略上游应答）、命中 `fake-ip-filter`（实测返回真实地址）、Fake-IP 接管（实测 `198.18.x.x`）、NXDOMAIN / NODATA / 上游失败 / 未启用 DNS 均有可读结果与正确判定。
- [x] DNS 覆写保存 / 关闭 / 核心状态变化后，诊断卡片联动展示最新状态并清空旧结果；核心运行中保存新覆盖需重启时诊断提示基于当前运行配置。
- [x] `export_diagnostics` 输出包含 `[DNS 诊断]` 区块且不含 Secret / DNS 服务器 / 策略服务器地址。
- [x] `cargo check --lib` 0 warning；`cargo test --lib` 全部通过（新增 DNS 诊断单测）；`pnpm typecheck` / `pnpm build` 通过。
- [x] 真实端到端（桌面应用 + 真实 Mihomo + 本地 DNS 桩 + CDP）通过；真实用户 AppData / 系统代理 / Run 基线恢复、无残留进程 / 端口 / 临时文件；文档提交并推送 `origin/main`。

## 6. 测试命令

```bash
cd src-tauri && cargo check --lib
cd src-tauri && cargo test --lib
pnpm typecheck && pnpm build
```

桌面端端到端：临时调试启动器 + `pnpm dev` + CDP + 真实 Mihomo + 本地 DNS 桩（`E:/WorkBuddy/2026-12-22-16-51-19/p4-003-e2e/`）。

## 7. 实际结果（2026-12-27）

- **后端**：
  - `models/dns.rs`：`DnsDiagSource`、`DnsAnswerRecord`、`DnsPolicyHit`、`DnsFakeIpInfo`、`DnsDiagnosisContext`、`DnsDiagnosisReport`（camelCase，不含 Secret / 凭据 / 完整配置）；`models/mihomo.rs`：`DnsQueryRecord` / `DnsQueryReply`。
  - `mihomo/controller.rs`：抽出 `fetch_dns_json`；`query_dns` 保持兼容；新增 `query_dns_records(name, type)` 与 `parse_dns_reply`（`Status`、`Answer[]{name,type,TTL,data}`，数据 `sanitize_log_line` + `truncate_chars`）。
  - `dns/validate.rs`：`normalize_diagnosis_input(domain, record_type)`（纯域名 / ASCII / 标签与总长校验；记录类型白名单 A / AAAA / CNAME / TXT / MX / NS，缺省 A）。
  - `dns/diagnose.rs`（新增）：`DnsDiagnosisStore`；`parse_effective_dns`（enable / enhanced-mode / 仅回环 listen / fake-ip-range / fake-ip-filter / nameserver-policy）；`pattern_matches`（精确 / `+.` / `*.` / 前导 `.` 后缀 / `*`；`geosite:` / `rule-set:` 不可静态匹配返回 `None`）、`pattern_specificity`、`match_policy`（精确 > `*.` > `+.`/后缀，同类最长后缀）；`evaluate_fake_ip` / `ipv4_in_cidr` / `build_fake_ip_note`；UDP A 查询报文编码与响应解析（压缩指针、环检测、截断安全）及 `probe_listener_a`（2 s 超时）；`dns_status_text` / `record_type_name` / `status_error` / `describe_dns_query_error`；临时核心（独立 `-d` 目录 `<app_data>/mihomo/diag/dns-<uuid>`、随机回环 TCP / UDP 端口、随机 Secret、复制并改写 `dns` 段（`listen` 替换为独立回环端口、`enable: true`）、`geodata::ensure_installed`、隐藏窗口启动、`/version` 6 s 就绪、`Drop` 停进程并删目录）；`diagnose_dns(paths, db, manager, domain, record_type)` 入口与 13 项单测（含 `select_running_backup`）。
  - **运行中核心配置一致性**：核心运行中保存 / 关闭 DNS 覆写会立即替换磁盘 `config.yaml`（`runtimeConfigChanged=true`），但运行中核心仍使用启动时加载的旧配置。`diagnose_dns` 在 `config_modified_after_start` 时从「启动后最早一份运行配置备份」（`mihomo/backups/config-<ms>.yaml`）恢复核心实际加载的配置做静态命中策略 / Fake-IP 判定，并在 `context.restartRequired=true` 的 `note` 中说明；找不到可用备份时回退当前 `config.yaml`。
  - `commands/dns.rs` + `lib.rs`：新增 async `diagnose_dns(domain, record_type?) -> AppResult<DnsDiagnosisReport>` 并写入 `DnsDiagnosisStore`；`DnsDiagnosisStore` 由 `app.manage` 注册；命令 68 → **69**。
  - `maintenance/diagnostics.rs`：`DiagnosticsInput.dns_diagnosis` 来自 `DnsDiagnosisStore::latest()`；`render_diagnostics` 在 `[DNS 摘要]` 后新增 `[DNS 诊断]` 区块（未执行 / 最近一次：域名、类型、UTC 时间、结果、执行方式、配置来源、`DNS 状态：NOERROR（0）`、耗时、答案最多 10 条、命中策略（仅模式，服务器列表不导出）、Fake-IP 判定与实测、失败原因、结论、配置说明）；更新测试断言与禁止项 `127.0.0.1:15354`。
- **前端**：
  - `types/dns.ts`：`DnsDiagSource`、`DnsDiagRecordType`、`DnsAnswerRecord`、`DnsPolicyHit`、`DnsFakeIpInfo`、`DnsDiagnosisContext`、`DnsDiagnosisReport`。
  - `services/tauri.ts::diagnoseDns(domain, recordType)`；`hooks/use-dns.ts::useDiagnoseDns()`（mutation，不重试）。
  - `features/settings/DnsDiagnosisSection.tsx`（新增）：概览（来源徽标 / 模式 / 监听 / Fake-IP 网段 / 策略条数 / 核心状态 / 需重启警示）；域名 + 记录类型表单；空 / 加载 / 错误 / 结果态（徽标、摘要、状态码、核心查询耗时、执行方式、配置快照、上下文说明、失败原因、答案列表、命中策略与说明、Fake-IP 判定 / 实测与说明）；DNS 状态签名（覆写开关、配置内容、需重启、核心运行状态）变化时自动清空旧结果并提示 `dns-diag-stale`；全部约定 `dns-diag-*` testid 已接入。
  - `features/settings/SettingsPage.tsx`：在 `DnsSettingsSection` 后接入 `DnsDiagnosisSection`；更新页面描述与徽标（加入「P4 · DNS 诊断」）。
- **验证**：
  - `cargo check --lib`：0 warning；`cargo test --lib`：**313 passed / 0 failed**（新增 17 项：`models::dns` 1、`mihomo::controller` 2、`dns::validate` 2、`dns::diagnose` 12）；`pnpm typecheck` / `pnpm build` 通过。
  - 桌面端端到端（`E:/WorkBuddy/2026-12-22-16-51-19/p4-003-e2e/`：`stubs.mjs`、`e2e.mjs`、`results.json`、`e2e.out`、`diagnostics-export.txt`、`stubs.log`、截图 01–10）：**25 / 25 通过、0 控制台错误**。覆盖：主核心未运行时临时诊断核心成功（A 10.0.0.1、Fake-IP 实测 `198.18.*`、无残留进程 / 端口 / 目录、配置逐字节未变）；主核心运行时经运行中核心诊断（策略 `+.policy.test → 127.0.0.1:15354` 由 stubB 真实应答 10.0.0.2，stubA 未收到该查询；精确 `exact.policy.test` 优先于 `+.policy.test`；`filtered.test` 命中 `fake-ip-filter` 实测返回真实 10.0.0.9；AAAA 记录 2001:db8::1；NODATA / NXDOMAIN / 非法输入可读失败）；保存覆写后 UI 旧结果清空 + `dns-diag-stale` + 需重启提示，重启前诊断基于运行中核心实际加载的旧配置（`a.override.test` 走 stubA 10.0.0.1 且不误报新策略），重启后命中新策略 `+.override.test`（stubB 10.0.0.2）；关闭覆写后同理（未重启时仍按旧覆写命中 `+.override.test`，磁盘候选已恢复订阅 DNS）；核心停止后 UI 旧结果清空，临时核心按候选配置诊断；无 DNS 订阅返回结构化失败且不启动临时核心、零上游查询；`export_diagnostics` 含 `[DNS 诊断]` 且不含策略服务器地址 / Secret。
- **清理与恢复**：真实用户 AppData 先完整备份、测试后原样恢复并逐文件 SHA-256 比对一致（16 文件，diff=0）；系统代理 5 键与 `original-proxy.json` 一致、无 `system_proxy_state.json`；Run 基线一致（无 `LanBridge` 值）；关闭测试应用后无 `lanbridge` / `mihomo*` 进程、测试端口（9222 / 1420 / 18795 / 1053 / 7890–9090 / 15353 / 15354）均空闲、`diag` 目录为空；临时启动器 `src-tauri/examples/` 与 `target/debug/examples` 已删除；AppData 备份副本已删除。
- **已知边界**：`geosite:` / `rule-set:` 等模式无法静态匹配时只标注说明、实际上游以真实解析结果为准；Fake-IP 实测只发送一次回环 UDP A 查询（AAAA 等非 A 查询按静态判定说明）；运行中核心若被外部修改 `config.yaml` 且无启动后备份可供恢复，静态判定回退当前 `config.yaml`（仍以 `restartRequired=true` 提示）；强杀应用时临时诊断目录可能残留（不参与运行配置）；DNS 诊断历史不持久化（仅会话内最近一次供导出）。
