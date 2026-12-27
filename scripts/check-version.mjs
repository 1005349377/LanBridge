#!/usr/bin/env node
/**
 * 校验应用版本号在 package.json / src-tauri/tauri.conf.json / src-tauri/Cargo.toml 三处一致。
 * 用法：node scripts/check-version.mjs   或   pnpm check:version
 * 任一处缺失、格式非法或不一致时以非 0 退出，供发布前检查与 CI 使用。
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SEMVER = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;

function readJson(rel) {
  return JSON.parse(fs.readFileSync(path.join(root, rel), "utf8"));
}

function readCargoPackageVersion(rel) {
  const lines = fs.readFileSync(path.join(root, rel), "utf8").split(/\r?\n/);
  // 只读取 [package] 段内的 version，避免误读依赖段中的 version 字段
  let inPackage = false;
  for (const line of lines) {
    const trimmed = line.trim();
    if (trimmed.startsWith("[")) {
      if (inPackage) break;
      inPackage = trimmed === "[package]";
      continue;
    }
    if (!inPackage) continue;
    const match = trimmed.match(/^version\s*=\s*"([^"]+)"/);
    if (match) return match[1];
  }
  return null;
}

const sources = [
  ["package.json", readJson("package.json").version],
  ["src-tauri/tauri.conf.json", readJson("src-tauri/tauri.conf.json").version],
  ["src-tauri/Cargo.toml", readCargoPackageVersion("src-tauri/Cargo.toml")],
];

let failed = false;
const values = new Set();
for (const [file, version] of sources) {
  if (!version) {
    console.error(`[check:version] 缺失版本号：${file}`);
    failed = true;
    continue;
  }
  if (!SEMVER.test(version)) {
    console.error(`[check:version] 版本号格式非法：${file} = ${version}`);
    failed = true;
  }
  values.add(version);
  console.log(`[check:version] ${file} = ${version}`);
}

if (values.size > 1) {
  console.error(`[check:version] 版本号不一致：${[...values].join(" / ")}`);
  failed = true;
}

if (failed) process.exit(1);
console.log(`[check:version] OK：三处版本一致（${[...values][0]}）`);
