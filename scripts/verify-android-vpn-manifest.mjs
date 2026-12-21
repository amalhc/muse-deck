import { readdir, readFile } from "node:fs/promises";
import { resolve } from "node:path";

const root = resolve("src-tauri/gen/android/app/build/intermediates/merged_manifest");
const manifests = [];

async function walk(dir) {
  let entries;
  try {
    entries = await readdir(dir, { withFileTypes: true });
  } catch {
    return;
  }
  for (const entry of entries) {
    const path = resolve(dir, entry.name);
    if (entry.isDirectory()) await walk(path);
    else if (entry.isFile() && entry.name.endsWith(".xml")) manifests.push(path);
  }
}

await walk(root);
if (manifests.length === 0) {
  throw new Error("No merged Android manifest found after Gradle build.");
}

const expected = [
  ['WireGuard GoBackend VPN service', /com\\.wireguard\\.android\\.backend\\.GoBackend\\$VpnService/],
  ['BIND_VPN_SERVICE protection', /android\\.permission\\.BIND_VPN_SERVICE/],
  ['VPN service intent action', /android\\.net\\.VpnService/],
];
const merged = (await Promise.all(manifests.map(path => readFile(path, "utf8")))).join("\\n");
const missing = expected.filter(([, pattern]) => !pattern.test(merged));
for (const [label, pattern] of expected) {
  console.log(`${pattern.test(merged) ? "PASS" : "FAIL"} ${label}`);
}
if (missing.length) {
  throw new Error(`Merged manifest is missing required VPN declarations: ${missing.map(([label]) => label).join(", ")}`);
}
