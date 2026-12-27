# P5-001 · 品牌图标、版本信息与安装包基础配置

- **阶段**：P5 发布与稳定性（第 1 项）
- **状态**：✅ 已完成（2026-12-27）
- **依赖**：P0-001（工程初始化 / 默认图标）、P4-ACCEPT（功能基线 `df1d39f`）
- **关联需求**：`PROJECT_SPEC.md` P5「Windows 安装包、图标、版本信息…」；发布验收清单「可独立安装，不依赖用户本机安装 Node.js」。

## 1. 目标

1. **品牌图标**：用 LanBridge（岚桥）自有品牌图标替换 P0 脚手架自带的默认 Tauri 图标，覆盖窗口 / 任务栏、系统托盘、安装器、卸载器、开始菜单快捷方式、Microsoft Store 资源；SVG 矢量源入库，可重复生成。
2. **版本信息与发布元数据**：
   - 三处版本号保持一致（`package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`，当前 0.1.0），提供可重复执行的版本一致性校验脚本 `pnpm check:version`；
   - `bundle` 元数据：`publisher`、`copyright`、`shortDescription`、`longDescription`、`category`；
   - 阶段标签切换至 P5（`AppInfo.phase`、侧边栏兜底、`lib.rs` 文档注释、README / AGENTS 阶段说明）。
3. **安装包基础配置**：
   - NSIS：`installMode: currentUser`（免管理员安装到用户目录）、安装 / 卸载界面简体中文 + 英文、显式安装器 / 卸载器图标、开始菜单文件夹 `LanBridge`、禁止降级；
   - MSI：禁用降级（`allowDowngrades: false`）；语言按实际构建能力验证（支持中文则设为 `zh-CN`，否则保留默认并记录）；
   - 打包产物继续同时输出 NSIS（`.exe`）与 MSI（`.msi`），保持 `pnpm tauri build` 一条命令可复现。
4. **验证**：图标源 SVG 生成全量图标且视觉可辨；`pnpm tauri build` 成功；核对 `.exe` 版本资源（ProductName / FileVersion / ProductVersion / CompanyName / LegalCopyright / FileDescription）、安装器图标与元数据、安装包文件名与体积；产物复制到 `E:/WorkBuddy/2026-12-22-16-51-19/package/` 并记录 SHA-256。

## 2. 范围

- 做：`assets/brand/app-icon.svg`（新增）；`src-tauri/icons/*`（由 `pnpm tauri icon` 重新生成）；`src-tauri/tauri.conf.json`（bundle / windows 配置）；`scripts/check-version.mjs`（新增）与 `package.json` 脚本；`src-tauri/src/models/app_info.rs`、`src-tauri/src/lib.rs`、`src/components/layout/Sidebar.tsx` 阶段标签；发布构建验证与产物复制；文档更新。
- 不做：安装 / 卸载生命周期钩子（P5-002）、自动更新（P5-003）、崩溃日志（P5-004）、配置迁移（P5-005）、安全审查（P5-006）；不改变版本号（仍为 0.1.0）；不引入新的 Rust / 前端依赖。

## 3. 实施方案

1. 设计并编写 `assets/brand/app-icon.svg`（1024×1024，圆角方底渐变 + 白色拱桥 / 桥墩 / 悬索几何，透明外缘），用 `pnpm tauri icon` 生成 `src-tauri/icons/` 全量图标（32x32、128x128、128x128@2x、icon.ico、icon.icns、icon.png、Square*Logo、StoreLogo）。
2. 检查托盘（`system/tray.rs` 使用 `icons/32x32.png`）、窗口图标（bundle 图标）、安装器图标（`nsis.installerIcon` / `uninstallerIcon`）是否全部指向新图标。
3. `tauri.conf.json` 增加 `bundle` 元数据与 `windows.nsis` / `windows.wix` 配置；`pnpm tauri build` 验证 NSIS 与 MSI 均可产出。
4. 新增 `scripts/check-version.mjs`（读取三处版本并校验格式与相等，失败 exit 1），加入 `package.json` 的 `check:version` 脚本。
5. 更新阶段标签为 `P5 · 发布与稳定性` 与文档；运行 `pnpm check:version`、`pnpm typecheck`、`pnpm build`、`cargo check --lib`、`cargo test --lib`。
6. 打包后核对 `.exe` 版本资源与安装包（体积、SHA-256、版本）；复制到交付目录并更新 `.agent` 文档、提交推送。

## 4. 验收标准

- [x] `assets/brand/app-icon.svg` 入库，`src-tauri/icons/` 全部为 LanBridge 品牌图标（非 Tauri 默认图标），托盘 / 窗口 / 安装器图标一致。
- [x] `pnpm check:version` 通过（三处版本均为 0.1.0），版本号不一致时返回非 0。
- [x] `tauri.conf.json` 包含 publisher / copyright / description / category 与 NSIS / MSI 基础配置；NSIS 为 `currentUser`、含简体中文与英文、显式图标；`allowDowngrades=false`。
- [x] `pnpm typecheck`、`pnpm build`、`cargo check --lib`（0 warning）、`cargo test --lib`（333 passed）通过。
- [x] `pnpm tauri build` 成功，`.exe` 版本资源与元数据正确，NSIS / MSI 安装包产出并可读；产物复制并记录 SHA-256。
- [x] 阶段标签与文档更新完成，提交推送 `origin/main`。

## 5. 测试命令

```bash
cd /e/project/loom_pc
export PATH="/c/Users/Administrator/.workbuddy/binaries/node/versions/22.23.4-6:$PATH"
pnpm check:version && pnpm typecheck && pnpm build
cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo check --lib
cd src-tauri && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy cargo test --lib
cd /e/project/loom_pc && env -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u NO_PROXY -u http_proxy -u https_proxy -u all_proxy -u no_proxy pnpm tauri build
```

## 6. 实际结果（2026-12-27）

- **品牌图标**：新增 `assets/brand/app-icon.svg`（1024×1024，蓝色渐变圆角方底 + 白色拱桥 / 吊杆 / 桥面 / 桥墩 / 水面几何），经 `pnpm tauri icon assets/brand/app-icon.svg -o src-tauri/icons` 生成 `32x32.png`、`64x64.png`、`128x128.png`、`128x128@2x.png`、`icon.ico`（6 个尺寸：16 / 24 / 32 / 48 / 64 / 256）、`icon.icns`、`icon.png`（512）、`Square30 ~ 310Logo`、`StoreLogo`；删除 CLI 额外生成的 `android/`、`ios/` 目录（非目标平台）。视觉核验：`icon.png` 为蓝底白色拱桥，`32x32.png` 小尺寸可辨识。托盘（`system/tray.rs` 内嵌 `icons/32x32.png`）、窗口 / 安装器（`bundle.icon`、`nsis.installerIcon` / `uninstallerIcon`）统一使用新图标；`target/release/resources/icon.ico` 与 `src-tauri/icons/icon.ico` SHA-256 一致（`bafbd519…da4a49`）。
- **版本与元数据**：`package.json` / `src-tauri/Cargo.toml` / `src-tauri/tauri.conf.json` 三处版本均 0.1.0；新增 `scripts/check-version.mjs` + `pnpm check:version`（逐段读取 `[package]` 的 version，semver 校验 + 一致性校验；实测一致 exit 0、人为不一致 exit 1）。`tauri.conf.json` 增加 `publisher: LanBridge`、`copyright: Copyright © 2026 LanBridge`、`category: Utility`、`shortDescription` / `longDescription`；`windows.allowDowngrades: false`、`webviewInstallMode: downloadBootstrapper (silent)`；`nsis`: `installMode currentUser`、`languages [SimpChinese, English]`、`displayLanguageSelector false`、`installerIcon` / `uninstallerIcon: icons/icon.ico`、`startMenuFolder: LanBridge`；`wix.language: zh-CN`。
- **阶段标签**：`AppInfo.phase = "P5 · 发布与稳定性"`（`models/app_info.rs`）、`Sidebar.tsx` 兜底常量同步、`lib.rs` 模块文档更新。
- **检查**：`pnpm check:version` 通过；`pnpm typecheck` exit 0；`pnpm build` exit 0（chunk 提示不变）；`cargo check --lib` 0 warning；`cargo test --lib` 首轮 332 passed / 1 failed（`profiles::remote::tests::enforces_size_limit_after_decompression`：`error sending request`，既有 I-019 回环桩偶发失败），单独复跑与全量复跑均 **333 passed / 0 failed**（20.85 s）。日志 `E:/WorkBuddy/2026-12-22-16-51-19/p5-001/{cargo-test-1,cargo-test-single,cargo-test-2}.log`。
- **打包**（`E:/WorkBuddy/2026-12-22-16-51-19/p5-001/tauri-build.log`，release 编译 4m08s，总计 5m28s，exit 0）：
  - `lanbridge.exe` 23,404,544 B；版本资源实测：FileDescription `LanBridge`、ProductName `LanBridge`、CompanyName `LanBridge`、LegalCopyright `Copyright © 2026 LanBridge`、FileVersion / ProductVersion `0.1.0`。
  - NSIS `LanBridge_0.1.0_x64-setup.exe` 22,770,154 B（21.72 MiB），SHA-256 `f1ea25e290bb375100e17d40e9cb3986b5645c89f9666d09d0b855450e7546ac`；版本资源 ProductName `LanBridge`、LegalCopyright 同上、FileVersion / ProductVersion `0.1.0`；生成的 `installer.nsi` 核验：`INSTALLMODE currentUser`、`RequestExecutionLevel user`、`MUI_LANGUAGE SimpChinese` + `MUI_LANGUAGE English`、`MUI_ICON` / `MUI_UNICON` 指向 `src-tauri/icons/icon.ico`、`STARTMENUFOLDER LanBridge`、`MANUFACTURER LanBridge`、`COPYRIGHT` 已写入。
  - MSI `LanBridge_0.1.0_x64_zh-CN.msi` 33,091,584 B（31.56 MiB），SHA-256 `7d2ce16738950c309c723387b52a34542fc78ddd4f837a8dd5625f45b719671d`；生成的 `main.wxs` 核验：`Language=!(loc.TauriLanguage)`（zh-CN 构建成功）、`Manufacturer=LanBridge`、`Version=0.1.0`、`ProductIcon` 引用新 `icon.ico`。
  - 交付目录 `E:/WorkBuddy/2026-12-22-16-51-19/package/` 已更新为新 `setup.exe` + `_zh-CN.msi`（移除旧 `_en-US.msi` 与旧 setup，避免同版本号混淆）；`target/release/bundle/msi` 中旧 en-US 产物同步清理。
- **遗留**：无；下一步 P5-002（安装 / 升级 / 卸载生命周期）。
