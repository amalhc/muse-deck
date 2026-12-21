/**
 * Fetch the pinned wireproxy sidecar and verify the official release archive
 * against a pinned SHA-256 before extraction. Binaries are never committed.
 */
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const VERSION = "v1.1.3";
const BASE = `https://github.com/windtf/wireproxy/releases/download/${VERSION}`;
const ASSETS = {
  "x86_64-pc-windows-msvc": {
    file: "wireproxy_windows_amd64.tar.gz",
    sha256: "bce041ea9fe0f8a3351301dcbe29cdf6a523bb25cf9c62f17ebb5699a8051d0f",
    binary: "wireproxy.exe",
  },
  "x86_64-apple-darwin": {
    file: "wireproxy_darwin_amd64.tar.gz",
    sha256: "5d89742a0f381d9508d3ad828a0d300dceee24fa49015427eaff42a23f7a50bd",
    binary: "wireproxy",
  },
  "aarch64-apple-darwin": {
    file: "wireproxy_darwin_arm64.tar.gz",
    sha256: "28d34342c48c309b628d9c06ab4efc05b82fba49821f360605c02139c02547a5",
    binary: "wireproxy",
  },
  "x86_64-unknown-linux-gnu": {
    file: "wireproxy_linux_amd64.tar.gz",
    sha256: "e88c1d090740373fc606c1bafd81d9a5eadc642cce5667616e20e9d7a444f51c",
    binary: "wireproxy",
  },
  "aarch64-unknown-linux-gnu": {
    file: "wireproxy_linux_arm64.tar.gz",
    sha256: "370e00bd2167960d1ecd1c3c1439715bbaa94a0a110a2040468670c9af6021b6",
    binary: "wireproxy",
  },
};

function hostTriple() {
  const key = `${process.platform}-${process.arch}`;
  const map = {
    "win32-x64": "x86_64-pc-windows-msvc",
    "darwin-x64": "x86_64-apple-darwin",
    "darwin-arm64": "aarch64-apple-darwin",
    "linux-x64": "x86_64-unknown-linux-gnu",
    "linux-arm64": "aarch64-unknown-linux-gnu",
  };
  if (!map[key]) throw new Error(`Unsupported host: ${key}`);
  return map[key];
}

async function fetchTarget(triple) {
  const asset = ASSETS[triple];
  if (!asset) throw new Error(`Unsupported target: ${triple}`);
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
  const outputDir = path.join(root, "src-tauri", "binaries");
  fs.mkdirSync(outputDir, { recursive: true });
  const outputName = triple.includes("windows")
    ? `wireproxy-${triple}.exe`
    : `wireproxy-${triple}`;
  const outputPath = path.join(outputDir, outputName);

  const url = `${BASE}/${asset.file}`;
  const response = await fetch(url, { redirect: "follow" });
  if (!response.ok) throw new Error(`wireproxy download failed: HTTP ${response.status}`);
  const archive = Buffer.from(await response.arrayBuffer());
  const actual = crypto.createHash("sha256").update(archive).digest("hex");
  if (actual !== asset.sha256) {
    throw new Error(`wireproxy SHA-256 mismatch for ${asset.file}; refusing to install binary`);
  }

  const tempDir = fs.mkdtempSync(path.join(outputDir, ".wireproxy-"));
  try {
    const archivePath = path.join(tempDir, asset.file);
    fs.writeFileSync(archivePath, archive);
    execFileSync("tar", ["-xzf", archivePath, "-C", tempDir], { stdio: "inherit" });
    const extractedPath = path.join(tempDir, asset.binary);
    if (!fs.existsSync(extractedPath)) throw new Error("wireproxy executable missing from verified archive");
    fs.copyFileSync(extractedPath, outputPath);
    if (process.platform !== "win32") fs.chmodSync(outputPath, 0o755);
  } finally {
    fs.rmSync(tempDir, { recursive: true, force: true });
  }
  process.stdout.write(`Verified wireproxy ${VERSION}: ${outputName}\n`);
}

const args = process.argv.slice(2);
const targets = args.includes("--all") ? Object.keys(ASSETS) : args.length ? args : [hostTriple()];
for (const target of targets) await fetchTarget(target);
