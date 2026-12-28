#!/usr/bin/env node
// LanBridge 发布脚本：生成带 Minisign 签名的更新清单（latest.json / latest.json.sig），
// 并可选择创建 GitHub Release、上传安装包与清单，再对线上 releases/latest 链路做下载校验。
//
// 用法：
//   node scripts/publish-release.mjs --help
//
// 示例（仅本地生成，不发布）：
//   LANBRIDGE_UPDATER_KEY=E:/path/updater.key LANBRIDGE_UPDATER_KEY_PASSWORD=*** \
//     node scripts/publish-release.mjs --notes "v0.1.0 首个公开版本" --notes-file release-notes/v0.1.0.md
//
// 示例（生成并发布到 GitHub Release）：
//   LANBRIDGE_UPDATER_KEY=E:/path/updater.key LANBRIDGE_UPDATER_KEY_PASSWORD=*** \
//     node scripts/publish-release.mjs --notes "v0.1.0 首个公开版本" --notes-file release-notes/v0.1.0.md \
//       --extra-asset ../package/LanBridge_0.1.0_x64_zh-CN.msi --publish --proxy http://127.0.0.1:7897
//
// 说明：
// - 私钥与口令只通过环境变量或参数传入，不写入任何文件；私钥文件与口令不得入库。
// - 清单格式与应用内 update::manifest 保持一致；签名兼容 Tauri signer（Minisign）。
// - `--publish` 需要 GITHUB_TOKEN / GH_TOKEN 环境变量，或本机 git 已保存的 GitHub 凭据。

import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import crypto from "node:crypto";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const TAURI_CLI = path.join(ROOT, "node_modules/@tauri-apps/cli/tauri.js");
const PUBKEY_PATH = path.join(ROOT, "src-tauri/keys/updater.pubkey");
const PLATFORM_KEY = "windows-x86_64";

const HELP = `LanBridge 发布脚本

用法：
  node scripts/publish-release.mjs [选项]

选项：
  --version <x.y.z>        发布版本号（默认读取 package.json，须与 tauri.conf.json / Cargo.toml 一致）
  --asset <path>          安装包路径（默认 src-tauri/target/release/bundle/nsis/LanBridge_<版本>_x64-setup.exe）
  --extra-asset <path>    仅随 Release 上传的附加文件，可重复（例如 MSI）；不写入更新清单
  --core <path>           可选：核心更新 JSON 文件（{version, notes?, urls[], sha256, size?}），并入清单 core 字段
  --notes <text>          写入更新清单 notes 字段的短说明
  --notes-file <path>     Release 正文 Markdown（默认 release-notes/<tag>.md，存在则使用）
  --key <path>            更新签名私钥（或环境变量 LANBRIDGE_UPDATER_KEY）
  --key-password <pwd>    私钥口令（或环境变量 LANBRIDGE_UPDATER_KEY_PASSWORD）
  --repo <owner/name>     GitHub 仓库（默认环境变量 GITHUB_REPOSITORY 或 git remote origin）
  --tag <tag>             发布标签（默认 v<版本>）
  --base-url <url>        清单内安装包下载地址前缀（默认 https://github.com/<repo>/releases/download/<tag>）
  --out <dir>             产物输出目录（默认 dist-release/<tag>）
  --publish               创建（或 --replace 更新）GitHub Release 并上传本地产物
  --replace               Release 已存在时更新正文并替换同名资产；标签已指向旧提交时请先自行处理
  --no-download-verify    发布后跳过安装包完整下载校验（默认会下载并比对 SHA-256 与大小）
  --proxy <url>           访问 GitHub / curl / git ls-remote 时使用的 HTTP(S) 代理
  -h, --help              显示本帮助

环境变量：
  LANBRIDGE_UPDATER_KEY            更新签名私钥路径
  LANBRIDGE_UPDATER_KEY_PASSWORD   私钥口令
  GITHUB_TOKEN / GH_TOKEN          GitHub 凭据（--publish 时使用；缺省尝试 git credential）
  GITHUB_REPOSITORY                默认仓库（owner/name）

产物（--out 目录）：
  LanBridge_<版本>_x64-setup.exe(+.sig)   安装包副本及其 Minisign 签名
  latest.json / latest.json.sig           更新清单及其 Minisign 签名
  release-meta.json                       本次发布摘要（哈希、大小、标签、仓库等）
`;

class PublishError extends Error {}

function fail(message) {
  throw new PublishError(message);
}

function log(...args) {
  console.log("[publish]", ...args);
}

function exists(p) {
  try {
    fs.accessSync(p);
    return true;
  } catch {
    return false;
  }
}

function sha256File(p) {
  return crypto.createHash("sha256").update(fs.readFileSync(p)).digest("hex");
}

function toCurlPath(p) {
  return p.replace(/\\/g, "/");
}

function parseArgs(argv) {
  const opts = { extraAssets: [], publish: false, replace: false, verifyDownload: true };
  const take = (name, inline, rest) => {
    if (inline !== undefined) return inline;
    const next = rest.shift();
    if (next === undefined || next.startsWith("--")) fail(`参数 ${name} 缺少取值`);
    return next;
  };
  const rest = [...argv];
  while (rest.length > 0) {
    const raw = rest.shift();
    let name = raw;
    let inline;
    if (raw.startsWith("--")) {
      const eq = raw.indexOf("=");
      if (eq > 2) {
        name = raw.slice(0, eq);
        inline = raw.slice(eq + 1);
      }
    }
    switch (name) {
      case "-h":
      case "--help":
        opts.help = true;
        break;
      case "--version":
        opts.version = take(name, inline, rest);
        break;
      case "--asset":
        opts.asset = take(name, inline, rest);
        break;
      case "--extra-asset":
        opts.extraAssets.push(take(name, inline, rest));
        break;
      case "--core":
        opts.core = take(name, inline, rest);
        break;
      case "--notes":
        opts.notes = take(name, inline, rest);
        break;
      case "--notes-file":
        opts.notesFile = take(name, inline, rest);
        break;
      case "--key":
        opts.key = take(name, inline, rest);
        break;
      case "--key-password":
        opts.keyPassword = take(name, inline, rest);
        break;
      case "--repo":
        opts.repo = take(name, inline, rest);
        break;
      case "--tag":
        opts.tag = take(name, inline, rest);
        break;
      case "--base-url":
        opts.baseUrl = take(name, inline, rest);
        break;
      case "--out":
        opts.out = take(name, inline, rest);
        break;
      case "--proxy":
        opts.proxy = take(name, inline, rest);
        break;
      case "--publish":
        if (inline !== undefined) fail(`参数 ${name} 不接受取值`);
        opts.publish = true;
        break;
      case "--replace":
        if (inline !== undefined) fail(`参数 ${name} 不接受取值`);
        opts.replace = true;
        break;
      case "--no-download-verify":
        if (inline !== undefined) fail(`参数 ${name} 不接受取值`);
        opts.verifyDownload = false;
        break;
      default:
        fail(`未知参数：${raw}（使用 --help 查看用法）`);
    }
  }
  return opts;
}

function checkVersions(cliVersion) {
  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8")).version;
  const tauri = JSON.parse(fs.readFileSync(path.join(ROOT, "src-tauri/tauri.conf.json"), "utf8")).version;
  const cargoText = fs.readFileSync(path.join(ROOT, "src-tauri/Cargo.toml"), "utf8");
  const cargoMatch = cargoText.match(/^version\s*=\s*"([^"]+)"/m);
  const cargo = cargoMatch ? cargoMatch[1] : null;
  if (!pkg || pkg !== tauri || pkg !== cargo) {
    fail(`三处版本不一致：package.json=${pkg}，tauri.conf.json=${tauri}，Cargo.toml=${cargo}`);
  }
  if (!/^\d+\.\d+\.\d+$/.test(pkg)) {
    fail(`版本号格式应为 x.y.z：${pkg}`);
  }
  const version = cliVersion || pkg;
  if (version !== pkg) {
    fail(`--version ${version} 与仓库当前版本 ${pkg} 不一致（请先修改版本号并重新构建安装包）`);
  }
  return version;
}

function normalizeRepo(value) {
  const m = String(value).trim().match(/^([A-Za-z0-9_.-]+)\/([A-Za-z0-9_.-]+)$/);
  if (!m) fail(`仓库格式无效：${value}（应为 owner/name）`);
  return `${m[1]}/${m[2]}`;
}

function resolveRepo(arg) {
  if (arg) return normalizeRepo(arg);
  if (process.env.GITHUB_REPOSITORY) return normalizeRepo(process.env.GITHUB_REPOSITORY);
  const r = spawnSync("git", ["remote", "get-url", "origin"], { cwd: ROOT, encoding: "utf8" });
  const remote = (r.stdout || "").trim();
  const m = remote.match(/github\.com[:/]([^/]+\/[^/]+?)(?:\.git)?$/);
  if (r.status !== 0 || !m) {
    fail("无法从 git remote origin 解析 GitHub 仓库，请使用 --repo owner/name");
  }
  return normalizeRepo(m[1]);
}

function validateDownloadUrl(raw, label) {
  let url;
  try {
    url = new URL(raw);
  } catch {
    fail(`${label} 不是有效 URL：${raw}`);
  }
  if (!url.hostname) fail(`${label} 缺少主机名：${raw}`);
  if (url.protocol === "https:") return raw;
  const loopback = ["localhost", "127.0.0.1", "::1", "[::1]"].includes(url.hostname);
  if (url.protocol === "http:" && loopback) return raw;
  fail(`${label} 必须使用 HTTPS（仅本机回环地址允许 HTTP）：${raw}`);
}

function loadCoreSpec(corePath) {
  const abs = path.resolve(process.cwd(), corePath);
  if (!exists(abs)) fail(`找不到核心更新 JSON 文件：${abs}`);
  let raw;
  try {
    raw = JSON.parse(fs.readFileSync(abs, "utf8"));
  } catch (err) {
    fail(`核心更新 JSON 解析失败：${err.message}`);
  }
  if (typeof raw.version !== "string" || !raw.version.trim() || /\s/.test(raw.version)) {
    fail("核心更新 version 无效（应为非空且不含空白，如 v1.19.36）");
  }
  if (typeof raw.sha256 !== "string" || !/^[0-9a-fA-F]{64}$/.test(raw.sha256)) {
    fail("核心更新 sha256 必须为 64 位十六进制");
  }
  if (!Array.isArray(raw.urls) || raw.urls.length === 0) {
    fail("核心更新 urls 不能为空");
  }
  raw.urls.forEach((url, index) => validateDownloadUrl(String(url), `core.urls[${index}]`));
  if (raw.size !== undefined && (!Number.isInteger(raw.size) || raw.size <= 0)) {
    fail("核心更新 size 必须为正整数");
  }
  const core = { version: raw.version };
  if (raw.notes) core.notes = String(raw.notes);
  core.urls = raw.urls.map(String);
  core.sha256 = raw.sha256.toLowerCase();
  if (raw.size !== undefined) core.size = raw.size;
  return core;
}

function decodeBase64Text(text) {
  const cleaned = text.trim().replace(/\s+/g, "");
  return Buffer.from(cleaned, "base64").toString("utf8");
}

/** 从 Minisign 公钥文本中取出 key id（十六进制）。 */
function pubkeyKeyId(pubkeyText) {
  const lines = pubkeyText
    .trim()
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line && !line.startsWith("untrusted comment:"));
  if (lines.length === 0) fail("更新公钥为空");
  const bytes = Buffer.from(lines[0], "base64");
  if (bytes.length < 10) fail("更新公钥格式无效");
  return bytes.subarray(2, 10).toString("hex");
}

/** 从 Tauri .sig 内容（Base64 包裹的 Minisign 文本）中取出 key id（十六进制）。 */
function signatureKeyId(sigText) {
  const trimmed = sigText.trim();
  if (!trimmed) fail("签名为空");
  const text = trimmed.startsWith("untrusted comment:") ? trimmed : decodeBase64Text(trimmed);
  const lines = text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  if (lines.length < 4) fail("签名格式无效");
  const bytes = Buffer.from(lines[1], "base64");
  if (bytes.length < 10) fail("签名格式无效");
  return bytes.subarray(2, 10).toString("hex");
}

function signFile(file, keyPath, password, label) {
  if (!exists(TAURI_CLI)) {
    fail(`未找到 Tauri CLI（${TAURI_CLI}）：请先在仓库根目录执行 pnpm install`);
  }
  if (!exists(keyPath)) {
    fail(`找不到更新签名私钥：${keyPath}（使用 --key 或环境变量 LANBRIDGE_UPDATER_KEY 指定）`);
  }
  const sigPath = `${file}.sig`;
  fs.rmSync(sigPath, { force: true });
  const r = spawnSync(
    process.execPath,
    [TAURI_CLI, "signer", "sign", "-f", keyPath, "-p", password, file],
    { cwd: ROOT, encoding: "utf8", timeout: 240_000 },
  );
  const sigText = exists(sigPath) ? fs.readFileSync(sigPath, "utf8").trim() : "";
  if (r.status !== 0 || !sigText) {
    const detail = `${(r.stdout || "").trim().slice(-300)} ${(r.stderr || "").trim().slice(-300)}`.trim();
    fail(`${label}签名失败（退出码 ${r.status}）：${detail}`);
  }
  return sigText;
}

function buildManifest({ version, notes, baseUrl, assetName, assetSig, assetSha256, assetSize, core }) {
  const manifest = { version };
  if (notes && notes.trim()) manifest.notes = notes.trim();
  manifest.pubDate = new Date().toISOString();
  manifest.platforms = {
    [PLATFORM_KEY]: {
      url: `${baseUrl}/${assetName}`,
      signature: assetSig,
      sha256: assetSha256,
      size: assetSize,
    },
  };
  if (core) manifest.core = core;
  return manifest;
}

function humanSize(bytes) {
  return `${bytes} B（${(bytes / 1024 / 1024).toFixed(2)} MiB）`;
}

function formatTableRow(name, size, sha256) {
  return `| \`${name}\` | ${size} B | \`${sha256}\` |`;
}

function defaultReleaseBody(meta) {
  const lines = [
    `## LanBridge ${meta.tag}`,
    "",
    "### 下载",
    "",
    "| 文件 | 大小 | SHA-256 |",
    "|---|---|---|",
    formatTableRow(meta.appAsset.name, meta.appAsset.size, meta.appAsset.sha256),
    ...meta.extraAssets.map((asset) => formatTableRow(asset.name, asset.size, asset.sha256)),
    "",
    `安装包（推荐）：\`${meta.appAsset.name}\`。校验方式：\`Get-FileHash .\\${meta.appAsset.name} -Algorithm SHA256\`。`,
    "",
    "### 更新清单",
    "",
    `- 清单地址：\`https://github.com/${meta.repo}/releases/latest/download/latest.json\``,
    "- 应用内「设置 → 应用与核心更新 → 检查更新」使用该清单与同址 `.sig`（Minisign 签名）。",
    "- 校验不通过的安装包不会被下载或执行；请只从本仓库 Release 下载。",
    "",
  ];
  return lines.join("\n");
}

function generateArtifacts(opts) {
  const version = checkVersions(opts.version);
  const tag = opts.tag || `v${version}`;
  if (!/^[A-Za-z0-9._-]+$/.test(tag)) fail(`标签格式无效：${tag}`);
  const repo = resolveRepo(opts.repo);
  const baseUrl = (opts.baseUrl || `https://github.com/${repo}/releases/download/${tag}`).replace(/\/+$/, "");
  validateDownloadUrl(`${baseUrl}/latest.json`, "--base-url");
  if (opts.baseUrl && !opts.baseUrl.replace(/\/+$/, "").startsWith("http")) {
    fail(`--base-url 必须以 http(s):// 开头：${opts.baseUrl}`);
  }

  const setupName = `LanBridge_${version}_x64-setup.exe`;
  const assetSrc = path.resolve(
    process.cwd(),
    opts.asset || path.join(ROOT, "src-tauri/target/release/bundle/nsis", setupName),
  );
  if (!exists(assetSrc)) {
    fail(`找不到安装包：${assetSrc}（请先执行 pnpm tauri build，或使用 --asset 指定路径）`);
  }
  if (path.basename(assetSrc) !== setupName) {
    fail(`安装包文件名应为 ${setupName}（当前为 ${path.basename(assetSrc)}）；文件名需与版本号和清单地址一致`);
  }

  const keyPathRaw = opts.key || process.env.LANBRIDGE_UPDATER_KEY;
  const password = opts.keyPassword ?? process.env.LANBRIDGE_UPDATER_KEY_PASSWORD;
  if (!keyPathRaw) fail("缺少更新签名私钥：请使用 --key 或环境变量 LANBRIDGE_UPDATER_KEY");
  if (password === undefined || password === "") {
    fail("缺少更新签名私钥口令：请使用 --key-password 或环境变量 LANBRIDGE_UPDATER_KEY_PASSWORD");
  }
  const keyPath = path.resolve(process.cwd(), keyPathRaw);
  if (!exists(PUBKEY_PATH)) fail(`缺少内置更新公钥：${PUBKEY_PATH}`);

  for (const extra of opts.extraAssets) {
    const abs = path.resolve(process.cwd(), extra);
    if (!exists(abs)) fail(`找不到附加资产：${abs}`);
  }

  const extras = opts.extraAssets.map((extra) => {
    const abs = path.resolve(process.cwd(), extra);
    const name = path.basename(abs);
    if (name === setupName || name === "latest.json" || name === "latest.json.sig") {
      fail(`附加资产文件名与发布产物冲突：${name}`);
    }
    return { src: abs, name };
  });
  if (new Set(extras.map((e) => e.name)).size !== extras.length) {
    fail("附加资产中存在重名文件");
  }

  const outDir = path.resolve(process.cwd(), opts.out || path.join(ROOT, "dist-release", tag));
  fs.rmSync(outDir, { recursive: true, force: true });
  fs.mkdirSync(outDir, { recursive: true });

  // 1. 安装包副本 + 签名（放入独立输出目录，不污染源交付目录）
  const outSetup = path.join(outDir, setupName);
  fs.copyFileSync(assetSrc, outSetup);
  const assetSize = fs.statSync(outSetup).size;
  const assetSha256 = sha256File(outSetup);
  const assetSig = signFile(outSetup, keyPath, password, "安装包");

  // 2. 签名私钥必须与内置公钥匹配，否则应用无法验证清单
  const pubkeyText = fs.readFileSync(PUBKEY_PATH, "utf8");
  const pubkeyId = pubkeyKeyId(pubkeyText);
  if (signatureKeyId(assetSig) !== pubkeyId) {
    fail("签名使用的私钥与 src-tauri/keys/updater.pubkey 不匹配（key id 不一致），签出的清单无法被应用验证");
  }

  // 3. 清单 + 签名
  const core = opts.core ? loadCoreSpec(opts.core) : null;
  const manifest = buildManifest({
    version,
    notes: opts.notes,
    baseUrl,
    assetName: setupName,
    assetSig,
    assetSha256,
    assetSize,
    core,
  });
  const manifestPath = path.join(outDir, "latest.json");
  fs.writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`, "utf8");
  const manifestSig = signFile(manifestPath, keyPath, password, "更新清单");
  if (signatureKeyId(manifestSig) !== pubkeyId) {
    fail("更新清单签名使用的私钥与 src-tauri/keys/updater.pubkey 不匹配");
  }

  // 4. 附加资产（仅上传）
  const extraAssets = extras.map(({ src, name }) => {
    const target = path.join(outDir, name);
    fs.copyFileSync(src, target);
    return { name, file: target, size: fs.statSync(target).size, sha256: sha256File(target) };
  });

  // 5. Release 正文
  let body = "";
  if (opts.notesFile) {
    const notesPath = path.resolve(process.cwd(), opts.notesFile);
    if (!exists(notesPath)) fail(`找不到 Release 正文文件：${notesPath}`);
    body = fs.readFileSync(notesPath, "utf8");
  } else {
    const defaultNotes = path.join(ROOT, "release-notes", `${tag}.md`);
    if (exists(defaultNotes)) body = fs.readFileSync(defaultNotes, "utf8");
  }

  const meta = {
    version,
    tag,
    repo,
    generatedAt: new Date().toISOString(),
    appAsset: {
      name: setupName,
      file: outSetup,
      size: assetSize,
      sha256: assetSha256,
      signatureFile: `${setupName}.sig`,
    },
    extraAssets,
    manifest: {
      file: manifestPath,
      sha256: sha256File(manifestPath),
      size: fs.statSync(manifestPath).size,
      signatureFile: path.join(outDir, "latest.json.sig"),
    },
    coreIncluded: Boolean(core),
    manifestUrl: `${baseUrl}/latest.json`,
    defaultUpdateEndpoint: `https://github.com/${repo}/releases/latest/download/latest.json`,
  };
  if (!body.trim()) body = defaultReleaseBody(meta);

  const bodyPath = path.join(outDir, "release-body.md");
  fs.writeFileSync(bodyPath, body, "utf8");
  const metaPath = path.join(outDir, "release-meta.json");
  fs.writeFileSync(metaPath, `${JSON.stringify(meta, null, 2)}\n`, "utf8");

  log(`版本 ${version}（tag ${tag}，仓库 ${repo}）`);
  log(`输出目录：${outDir}`);
  log(`安装包：${setupName}，${humanSize(assetSize)}，SHA-256 ${assetSha256}`);
  log(`清单：latest.json（${meta.manifest.size} B），签名公钥 key id ${pubkeyId}`);
  log(`清单安装包地址：${manifest.platforms[PLATFORM_KEY].url}`);
  log(`默认更新端点：${meta.defaultUpdateEndpoint}`);
  if (extras.length) log(`附加资产：${extraAssets.map((e) => e.name).join("、")}`);

  return { ...meta, bodyPath, metaPath, outDir, body };
}

// ---------------- GitHub 发布 ----------------

function getToken() {
  const fromEnv = process.env.GITHUB_TOKEN || process.env.GH_TOKEN;
  if (fromEnv && fromEnv.trim()) return fromEnv.trim();
  const r = spawnSync("git", ["credential", "fill"], {
    cwd: ROOT,
    encoding: "utf8",
    input: "protocol=https\nhost=github.com\n\n",
    timeout: 20_000,
  });
  const line = (r.stdout || "")
    .split(/\r?\n/)
    .find((item) => item.startsWith("password="));
  if (r.status === 0 && line && line.length > "password=".length) {
    return line.slice("password=".length);
  }
  fail("未找到 GitHub 凭据：请设置 GITHUB_TOKEN 环境变量，或先配置 git 凭据（git credential）后重试");
}

function curlWithToken(token, proxy, args, timeout = 120_000) {
  const config = [
    `header = "Authorization: Bearer ${token}"`,
    'header = "Accept: application/vnd.github+json"',
    'header = "X-GitHub-Api-Version: 2022-11-28"',
    'user-agent = "lanbridge-publish-release"',
    "silent",
    "",
  ].join("\n");
  const fullArgs = ["-K", "-", ...args];
  if (proxy) fullArgs.push("--proxy", proxy);
  const r = spawnSync("curl", fullArgs, {
    cwd: ROOT,
    encoding: "utf8",
    input: config,
    timeout,
    maxBuffer: 32 * 1024 * 1024,
  });
  if (r.error) {
    fail(`执行 curl 失败：${r.error.message}（请确认系统已安装 curl）`);
  }
  return r;
}

function parseCurlJson(r) {
  const out = r.stdout || "";
  const idx = out.lastIndexOf("\n");
  const codeText = idx >= 0 ? out.slice(idx + 1).trim() : "";
  const status = Number.parseInt(codeText, 10);
  const bodyText = idx >= 0 ? out.slice(0, idx) : out;
  let data = null;
  try {
    data = bodyText ? JSON.parse(bodyText) : null;
  } catch {
    data = null;
  }
  return {
    status: Number.isFinite(status) ? status : 0,
    data,
    text: `${bodyText || (r.stderr || "")}`.trim().slice(0, 800),
  };
}

function apiRequest(token, proxy, method, url, body) {
  const args = ["-sS", "-X", method, "-w", "\n%{http_code}"];
  let tmpFile = null;
  if (body !== undefined) {
    tmpFile = path.join(os.tmpdir(), `lanbridge-release-${process.pid}-${Date.now()}-${Math.random().toString(16).slice(2)}.json`);
    fs.writeFileSync(tmpFile, JSON.stringify(body), "utf8");
    args.push("-H", "Content-Type: application/json", "--data-binary", `@${toCurlPath(tmpFile)}`);
  }
  args.push(url);
  try {
    return parseCurlJson(curlWithToken(token, proxy, args));
  } finally {
    if (tmpFile) fs.rmSync(tmpFile, { force: true });
  }
}

function uploadAsset(token, proxy, repo, releaseId, file, name) {
  const url = `https://uploads.github.com/repos/${repo}/releases/${releaseId}/assets?name=${encodeURIComponent(name)}`;
  const args = [
    "-sS",
    "-X",
    "POST",
    "-H",
    "Content-Type: application/octet-stream",
    "--data-binary",
    `@${toCurlPath(file)}`,
    "--max-time",
    "1800",
    "-w",
    "\n%{http_code}",
    url,
  ];
  return parseCurlJson(curlWithToken(token, proxy, args, 1_860_000));
}

function downloadPublic(proxy, url, target) {
  const args = ["-sS", "-L", "--fail", "-o", toCurlPath(target), "--max-time", "1800"];
  if (proxy) args.push("--proxy", proxy);
  args.push(url);
  const r = spawnSync("curl", args, { cwd: ROOT, encoding: "utf8", timeout: 1_860_000 });
  if (r.error) fail(`执行 curl 失败：${r.error.message}`);
  return r;
}

function assertGitStateCleanAndPushed(proxy) {
  const status = spawnSync("git", ["status", "--porcelain"], { cwd: ROOT, encoding: "utf8" });
  if (status.status !== 0) fail("无法读取 git 状态");
  if ((status.stdout || "").trim()) {
    fail("工作区存在未提交改动：请先提交并推送，保证 Release 内容与仓库提交一致");
  }
  const head = spawnSync("git", ["rev-parse", "HEAD"], { cwd: ROOT, encoding: "utf8" }).stdout.trim();
  const gitArgs = ["ls-remote", "origin", "refs/heads/main"];
  const fullArgs = proxy
    ? ["-c", `http.proxy=${proxy}`, "-c", `https.proxy=${proxy}`, ...gitArgs]
    : gitArgs;
  const remote = spawnSync("git", fullArgs, { cwd: ROOT, encoding: "utf8", timeout: 60_000 });
  if (remote.error || remote.status !== 0) {
    fail(`无法查询远端 main：${(remote.stderr || remote.error?.message || "").trim().slice(0, 300)}（请检查网络或使用 --proxy）`);
  }
  const remoteSha = (remote.stdout || "").trim().split(/\s+/)[0];
  if (remoteSha !== head) {
    fail(`当前 HEAD（${head.slice(0, 12)}）与 origin/main（${remoteSha.slice(0, 12)}）不一致：请先推送后再发布`);
  }
  return head;
}

function publishRelease(opts, meta) {
  const token = getToken();
  const proxy = opts.proxy || null;
  const { repo, tag } = meta;
  const apiBase = `https://api.github.com/repos/${repo}`;

  assertGitStateCleanAndPushed(proxy);

  // 1. 创建或更新 Release
  const found = apiRequest(token, proxy, "GET", `${apiBase}/releases/tags/${encodeURIComponent(tag)}`);
  let release;
  if (found.status === 200) {
    if (!opts.replace) {
      fail(`Release ${tag} 已存在（${found.data?.html_url || ""}）；如需更新正文并替换同名资产，请加 --replace`);
    }
    log(`Release ${tag} 已存在，--replace 模式：更新正文并替换同名资产`);
    const patched = apiRequest(token, proxy, "PATCH", `${apiBase}/releases/${found.data.id}`, {
      name: `LanBridge ${tag}`,
      body: meta.body,
    });
    if (patched.status !== 200) {
      fail(`更新 Release 失败：HTTP ${patched.status} ${patched.text}`);
    }
    release = patched.data;
  } else if (found.status === 404) {
    const created = apiRequest(token, proxy, "POST", `${apiBase}/releases`, {
      tag_name: tag,
      target_commitish: spawnSync("git", ["rev-parse", "HEAD"], { cwd: ROOT, encoding: "utf8" }).stdout.trim(),
      name: `LanBridge ${tag}`,
      body: meta.body,
      draft: false,
      prerelease: false,
      make_latest: "true",
    });
    if (created.status !== 201) {
      fail(`创建 Release 失败：HTTP ${created.status} ${created.text}`);
    }
    release = created.data;
    log(`已创建 Release ${tag}：${release.html_url}`);
  } else {
    fail(`查询 Release 失败：HTTP ${found.status} ${found.text}`);
  }

  // 2. 上传资产（README/清单约定：latest.json、latest.json.sig、安装包、附加资产）
  const uploads = [
    { label: "安装包", name: meta.appAsset.name, file: meta.appAsset.file },
    ...meta.extraAssets.map((asset) => ({ label: "附加资产", name: asset.name, file: asset.file })),
    { label: "更新清单", name: "latest.json", file: meta.manifest.file },
    { label: "清单签名", name: "latest.json.sig", file: meta.manifest.signatureFile },
  ];
  const existing = new Map((release.assets || []).map((asset) => [asset.name, asset]));
  for (const up of uploads) {
    if (existing.has(up.name)) {
      if (!opts.replace) {
        fail(`Release 已包含同名资产 ${up.name}；如需替换请加 --replace`);
      }
      const removed = apiRequest(token, proxy, "DELETE", `${apiBase}/releases/assets/${existing.get(up.name).id}`);
      if (removed.status !== 204) {
        fail(`删除旧资产 ${up.name} 失败：HTTP ${removed.status} ${removed.text}`);
      }
      log(`已删除同名旧资产：${up.name}`);
    }
  }
  for (const up of uploads) {
    const localSize = fs.statSync(up.file).size;
    const res = uploadAsset(token, proxy, repo, release.id, up.file, up.name);
    if (res.status !== 201 || !res.data || res.data.state !== "uploaded") {
      fail(`上传 ${up.name} 失败：HTTP ${res.status} ${res.text}`);
    }
    if (res.data.size !== localSize) {
      fail(`上传 ${up.name} 后大小不一致：本地 ${localSize} B，服务端 ${res.data.size} B`);
    }
    log(`已上传 ${up.label} ${up.name}（${localSize} B）`);
  }

  // 3. 核对 Release 状态
  const after = apiRequest(token, proxy, "GET", `${apiBase}/releases/tags/${encodeURIComponent(tag)}`);
  if (after.status !== 200) fail(`发布后读取 Release 失败：HTTP ${after.status} ${after.text}`);
  const finalRelease = after.data;
  if (finalRelease.draft || finalRelease.prerelease) {
    fail("Release 处于 draft 或 prerelease 状态：releases/latest 不会指向它，请检查发布设置");
  }
  const finalAssets = new Map((finalRelease.assets || []).map((asset) => [asset.name, asset]));
  for (const up of uploads) {
    const remote = finalAssets.get(up.name);
    if (!remote || remote.state !== "uploaded") {
      fail(`Release 资产 ${up.name} 不存在或未完成上传（state=${remote?.state ?? "missing"}）`);
    }
  }
  log(`Release 状态：非草稿、非预发布，${finalAssets.size} 个资产已上传`);

  // 4. 线上链路校验：releases/latest → latest.json(+.sig) → 安装包完整下载
  const latest = apiRequest(token, proxy, "GET", `${apiBase}/releases/latest`);
  if (latest.status === 200 && latest.data?.tag_name === tag) {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "lanbridge-release-verify-"));
    try {
      const checks = [
        ["latest.json", meta.manifest.file],
        ["latest.json.sig", meta.manifest.signatureFile],
      ];
      for (const [name, localFile] of checks) {
        const url = `https://github.com/${repo}/releases/latest/download/${name}`;
        const target = path.join(tmpDir, name);
        const dl = downloadPublic(proxy, url, target);
        if (dl.status !== 0) fail(`下载校验 ${url} 失败：${(dl.stderr || "").trim().slice(0, 300)}`);
        if (!fs.readFileSync(target).equals(fs.readFileSync(localFile))) {
          fail(`线上 ${name} 与本地生成的文件内容不一致`);
        }
        log(`校验通过：releases/latest/download/${name} 与本地一致`);
      }
      if (opts.verifyDownload) {
        const url = JSON.parse(fs.readFileSync(meta.manifest.file, "utf8")).platforms[PLATFORM_KEY].url;
        const target = path.join(tmpDir, meta.appAsset.name);
        const dl = downloadPublic(proxy, url, target);
        if (dl.status !== 0) fail(`下载校验安装包失败：${(dl.stderr || "").trim().slice(0, 300)}`);
        const size = fs.statSync(target).size;
        const sha256 = sha256File(target);
        if (size !== meta.appAsset.size || sha256 !== meta.appAsset.sha256) {
          fail(`线上安装包与本地不一致：size ${size}/${meta.appAsset.size}，sha256 ${sha256}/${meta.appAsset.sha256}`);
        }
        log(`校验通过：线上安装包完整下载，SHA-256 与大小一致（${humanSize(size)}）`);
      }
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  } else {
    log(`警告：releases/latest 当前指向 ${latest.data?.tag_name ?? "未知"}，不是 ${tag}；跳过 latest 下载链路校验`);
  }

  log(`发布完成：${finalRelease.html_url}`);
  log(`默认更新端点：${meta.defaultUpdateEndpoint}`);
  return finalRelease;
}

function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (opts.help) {
    process.stdout.write(HELP);
    return;
  }
  if (opts.replace && !opts.publish) fail("--replace 只能与 --publish 一起使用");
  const meta = generateArtifacts(opts);
  if (opts.publish) {
    publishRelease(opts, meta);
  } else {
    log("仅生成本地产物（未指定 --publish，未创建 GitHub Release）");
  }
}

try {
  main();
} catch (err) {
  if (err instanceof PublishError) {
    console.error(`[publish] 错误：${err.message}`);
  } else {
    console.error("[publish] 未预期的错误：", err);
  }
  process.exit(1);
}
