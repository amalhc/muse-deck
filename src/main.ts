import "./style.css";
import { invoke } from "@tauri-apps/api/core";
import { load, save, type State, type Account } from "./store";

let state: State = load();
let filter = "all";
let query = "";
type WireGuardProfile = { id: string; name: string; endpointHost: string; endpointPort: number; addressCount: number; dnsServers: string[]; fullTunnel: boolean; hasPresharedKey: boolean; mtu: number | null; persistentKeepalive: number };
type RouteStatus = { generation: number; phase: string; profileId: string | null; directIp: string | null; exitIp: string | null; error: string | null };
let vpnProfiles: WireGuardProfile[] = [];
let routeStatus: RouteStatus = { generation: 0, phase: "direct", profileId: null, directIp: null, exitIp: null, error: null };
const root = document.querySelector<HTMLDivElement>("#app")!;
const isTauri = "__TAURI_INTERNALS__" in window;
const isAndroid = isTauri && /Android/i.test(navigator.userAgent);
const isDesktop = isTauri && !isAndroid;

const esc = (value: string) =>
  value.replace(/[&<>"']/g, (char) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[char] || char,
  );

function draw() {
  const current = state.accounts.find((account) => account.id === state.selected);
  const list = state.accounts
    .filter((account) =>
      (filter === "all" || filter === account.status || (filter === "pinned" && account.pinned)) &&
      account.name.toLowerCase().includes(query.toLowerCase()),
    )
    .sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.createdAt - a.createdAt);

  root.innerHTML = `
    <div class="layout">
      <aside>
        <div class="brand"><b>M</b><div><strong>Muse Deck</strong><small>WORKSPACE</small></div></div>
        <div class="label">ACCOUNTS <button id="add">＋</button></div>
        <input id="search" placeholder="Search workspaces…" value="${esc(query)}">
        <nav>${["all", "active", "sleeping", "pinned"].map((item) =>
          `<button data-filter="${item}" class="${filter === item ? "on" : ""}">${item}</button>`,
        ).join("")}</nav>
        <div class="accounts">${list.map((account) =>
          `<button data-id="${esc(account.id)}" class="account ${current?.id === account.id ? "chosen" : ""}">
            <i>${esc(account.name[0] || "M")}</i>
            <span>${esc(account.name)}<small>${account.status}</small></span>
            <em>${account.pinned ? "◆" : ""}</em>
          </button>`,
        ).join("")}</div>
        <footer>${isDesktop ? "NATIVE DESKTOP · v0.2" : isAndroid ? "ANDROID · v0.2" : "BROWSER PREVIEW · v0.2"}</footer>
      </aside>
      <main>
        <header><div><small>YOUR WORKSPACE</small><h1>${current ? esc(current.name) : "Welcome"}</h1></div><span class="pill">PHASE 2</span></header>
        <section class="route"><b>⌁</b><div><strong>${isAndroid ? "Device VPN route" : "App-only route"} · ${esc(routeStatus.phase)}</strong><small>${routeStatus.exitIp ? `Exit IP: ${esc(routeStatus.exitIp)}` : routeStatus.error ? esc(routeStatus.error) : routeStatus.phase === "direct" ? "Traffic is using the normal connection." : routeStatus.phase === "connected" && isAndroid ? "Android VPN service reports UP; peer handshake, DNS routing, and exit IP are not verified." : isAndroid ? "Android is changing the device VPN route; traffic may remain direct until the VPN is active." : "Traffic is blocked while the route changes."}</small></div><span>${routeStatus.phase === "connected" ? (isAndroid ? "● Service active · unverified" : "● VPN connected") : routeStatus.phase === "direct" ? "● Direct" : routeStatus.phase === "connecting" ? "● Connecting" : routeStatus.phase === "disconnecting" ? "● Disconnecting" : "● Blocked"}</span>${routeStatus.phase !== "direct" ? '<button id="disconnect">Return to direct</button>' : ""}</section>
        <input id="wg-config" type="file" accept=".conf,text/plain" hidden>
        ${current ? `
          <section class="hero">
            <small>ACCOUNT WORKSPACE</small>
            <h2>All your workspaces.<br>One calm place.</h2>
            <p>${isAndroid ? "Android opens each workspace in its own browser profile. Sessions stay separate when supported by System WebView." : "Each account opens in its own native browser profile. Sign in separately; sessions stay separated."}</p>
            <button id="open" ${routeStatus.phase === "connecting" || routeStatus.phase === "disconnecting" ? "disabled" : ""}>${isDesktop || isAndroid ? "Open isolated workspace ↗" : "Preview Muse.ai ↗"}</button>
            <div class="orb">M</div>
          </section>
          <h3>Workspace controls</h3>
          <section class="cards">
            <article><b>◉ Session</b><p>Current state: ${current.status}. ${isAndroid ? "Android opens this workspace in a dedicated WebView profile with separate cookies and storage." : "Account login is handled in its own browser profile."}</p><button id="sleep" ${routeStatus.phase === "connecting" || routeStatus.phase === "disconnecting" ? "disabled" : ""}>${current.status === "active" ? "Hide workspace" : "Show workspace"} →</button></article>
            <article><b>◆ Quick access</b><p>${current.pinned ? "Pinned to the top of your list." : "Pin this workspace for quick access."}</p><button id="pin">${current.pinned ? "Unpin" : "Pin workspace"} →</button></article>
            <article><b>⛨ Privacy</b><p>${isAndroid ? "Android uses separate WebView profiles; support depends on the installed System WebView." : "Account webviews do not receive the shell's Tauri command permissions."}</p><small>PROFILE ISOLATION</small></article>
            <article><b>⌫ Remove workspace</b><p>${isAndroid ? "Remove this workspace and its isolated browser profile. Close its workspace window first." : "Delete this account label and its local browser profile. Close its account window first."}</p><button id="forget">Remove workspace →</button></article>
            <article><b>⇧ WireGuard profiles</b><p>${vpnProfiles.length} profile(s) saved encrypted in the OS-backed vault. ${isAndroid ? "Android VpnService routes device traffic according to the imported profile. Full-tunnel profiles may route all device traffic through the VPN." : "Connect verifies the exit IP before routing account windows; other device apps are not routed."}</p>
              <div class="profile-list">${vpnProfiles.map((profile) => `<div class="profile-row"><span>${esc(profile.name)}<small>${isAndroid ? "Encrypted in Android Keystore" : `${esc(profile.endpointHost)}:${profile.endpointPort} · ${profile.fullTunnel && profile.dnsServers.length ? "Ready" : "Needs full routes + DNS"}`}</small></span><button data-wg-connect="${esc(profile.id)}" ${routeStatus.phase === "connecting" || routeStatus.phase === "disconnecting" ? "disabled" : ""}>${routeStatus.profileId === profile.id && routeStatus.phase === "connected" ? (isAndroid ? "Service active" : "Connected") : "Connect"}</button><button data-wg-delete="${esc(profile.id)}">Delete</button></div>`).join("") || "<small>No imported profiles yet.</small>"}</div>
              <button id="import-wg">Import encrypted .conf →</button></article>
          </section>` : "<p>Select or add a workspace.</p>"}
        <footer class="disclaimer">Independent implementation · Credentials are not stored by the workspace shell</footer>
      </main>
    </div>`;
  bind(current);
}

function mutate(update: (value: State) => void) {
  update(state);
  save(state);
  draw();
}

function bind(current?: Account) {
  root.querySelectorAll<HTMLElement>("[data-filter]").forEach((element) =>
    element.addEventListener("click", () => { filter = element.dataset.filter || "all"; draw(); }),
  );
  root.querySelectorAll<HTMLElement>("[data-id]").forEach((element) =>
    element.addEventListener("click", () => mutate((value) => { value.selected = element.dataset.id || null; })),
  );

  const search = root.querySelector<HTMLInputElement>("#search")!;
  search.addEventListener("input", () => {
    query = search.value;
    const position = search.selectionStart || query.length;
    draw();
    const next = root.querySelector<HTMLInputElement>("#search")!;
    next.focus();
    next.setSelectionRange(position, position);
  });

  root.querySelector("#add")?.addEventListener("click", add);
  root.querySelector("#sleep")?.addEventListener("click", async () => {
    if (!current) return;
    try {
      if (current.status === "active") {
        if (isDesktop) await invoke("hide_account_workspace", { accountId: current.id });
        else if (isAndroid) await invoke("plugin:wireguard|closeWorkspace", { accountId: current.id });
        mutate((value) => {
          const account = value.accounts.find((item) => item.id === current.id);
          if (account) account.status = "sleeping";
        });
      } else {
        if (isDesktop) {
          await invoke("open_account_workspace", { accountId: current.id, accountName: current.name });
        } else if (isAndroid) {
          await invoke("plugin:wireguard|openWorkspace", { accountId: current.id, accountName: current.name });
        }
        mutate((value) => {
          const account = value.accounts.find((item) => item.id === current.id);
          if (account) account.status = "active";
        });
      }
    } catch (error) {
      alert(`Could not change workspace state: ${String(error)}`);
    }
  });
  root.querySelector("#pin")?.addEventListener("click", () => mutate((value) => {
    const account = value.accounts.find((item) => item.id === value.selected);
    if (account) account.pinned = !account.pinned;
  }));
  root.querySelector("#disconnect")?.addEventListener("click", async () => {
    if (!isTauri) return;
    routeStatus = { ...routeStatus, phase: "disconnecting", error: null };
    draw();
    try {
      if (isAndroid) {
        const result = await invoke<{ phase: string }>("plugin:wireguard|disconnect");
        routeStatus = { generation: routeStatus.generation + 1, phase: result.phase, profileId: null, directIp: null, exitIp: null, error: null };
      } else {
        routeStatus = await invoke<RouteStatus>("disconnect_wireguard");
      }
      draw();
    } catch (error) {
      await refreshRouteStatus();
      alert(`Could not disconnect VPN: ${String(error)}`);
    }
  });
  root.querySelectorAll<HTMLElement>("[data-wg-connect]").forEach((element) =>
    element.addEventListener("click", async () => {
      const id = element.dataset.wgConnect;
      if (!id || !isTauri) return;
      routeStatus = { generation: routeStatus.generation + 1, phase: "connecting", profileId: id, directIp: null, exitIp: null, error: null };
      draw();
      try {
        if (isAndroid) {
          const permission = await invoke<{ granted: boolean }>("plugin:wireguard|requestPermission");
          if (!permission.granted) throw new Error("VPN_PERMISSION_DENIED");
          const connected = await invoke<{ phase: string; profileId: string }>("plugin:wireguard|connect", { profileId: id });
          routeStatus = { generation: routeStatus.generation + 1, phase: connected.phase, profileId: connected.profileId, directIp: null, exitIp: null, error: null };
        } else {
          routeStatus = await invoke<RouteStatus>("connect_wireguard_profile", { profileId: id });
        }
        draw();
      } catch (error) {
        await refreshRouteStatus();
        alert(`${isAndroid ? "VPN could not be activated. Android may continue using the normal network; do not assume traffic is blocked." : "VPN connection failed. Traffic remains blocked until you choose Return to direct."}\\n${String(error)}`);
      }
    }),
  );
  root.querySelector("#import-wg")?.addEventListener("click", () => {
    if (!isTauri) {
      alert("WireGuard import is available in the native app build.");
      return;
    }
    root.querySelector<HTMLInputElement>("#wg-config")?.click();
  });
  root.querySelector<HTMLInputElement>("#wg-config")?.addEventListener("change", async (event) => {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    let configText = "";
    try {
      const profileName = prompt("Name this VPN location", file.name.replace(/\\.conf$/i, ""));
      if (!profileName?.trim()) return;
      configText = await file.text();
      if (isAndroid) {
        const profileId = crypto.randomUUID();
        await invoke("plugin:wireguard|saveProfile", { profileId, name: profileName.trim(), config: configText });
        await refreshVpnProfiles();
        alert(`Saved "${profileName.trim()}" encrypted with Android Keystore. Connect it from the profile list.`);
        return;
      }
      const saved = await invoke<WireGuardProfile>("save_wireguard_profile", {
        profileName: profileName.trim(),
        configText,
      });
      await refreshVpnProfiles();
      alert(`Saved "${saved.name}" encrypted in the OS credential-backed vault.\nEndpoint: ${saved.endpointHost}:${saved.endpointPort}\nFull tunnel: ${saved.fullTunnel ? "yes" : "no"}\n\nYou can connect this saved profile from the list.`);
    } catch (error) {
      alert(`Profile import failed: ${String(error)}`);
    } finally {
      configText = "";
      input.value = "";
    }
  });
  root.querySelectorAll<HTMLElement>("[data-wg-delete]").forEach((element) =>
    element.addEventListener("click", async () => {
      const id = element.dataset.wgDelete;
      const profile = vpnProfiles.find((item) => item.id === id);
      if (!id || !profile) return;
      if (routeStatus.profileId === id && (routeStatus.phase === "connected" || routeStatus.phase === "connecting")) {
        alert("Disconnect this VPN profile before deleting it.");
        return;
      }
      if (!confirm(`Delete encrypted VPN profile "${profile.name}"?`)) return;
      try {
        if (isAndroid) await invoke("plugin:wireguard|deleteProfile", { profileId: id });
        else await invoke("remove_wireguard_profile", { profileId: id });
        await refreshVpnProfiles();
      } catch (error) {
        alert(`Could not delete VPN profile: ${String(error)}`);
      }
    }),
  );
  root.querySelector("#forget")?.addEventListener("click", async () => {
    if (!current) return;
    const accepted = confirm(isAndroid ? `Remove the workspace label "${current.name}"?` : `Remove "${current.name}" and delete its local Muse browser profile? This signs that profile out on this device.`);
    if (!accepted) return;
    try {
      if (isDesktop) await invoke("forget_account_profile", { accountId: current.id });
      else if (isAndroid) await invoke("plugin:wireguard|deleteWorkspace", { accountId: current.id });
      mutate((value) => {
        value.accounts = value.accounts.filter((item) => item.id !== current.id);
        value.selected = value.accounts[0]?.id ?? null;
      });
    } catch (error) {
      alert(`Could not remove the profile. Close its account window and retry. Details: ${String(error)}`);
    }
  });
  root.querySelector("#open")?.addEventListener("click", async () => {
    if (!current) return;
    if (isAndroid) {
      try {
        await invoke("plugin:wireguard|openWorkspace", { accountId: current.id, accountName: current.name });
        mutate((value) => { const account = value.accounts.find((item) => item.id === current.id); if (account) account.status = "active"; });
      } catch (error) { alert(`Could not open isolated Android workspace: ${String(error)}`); }
      return;
    }
    if (!isDesktop) {
      window.open("https://muse.ai", "_blank", "noopener,noreferrer");
      return;
    }
    try {
      await invoke("open_account_workspace", { accountId: current.id, accountName: current.name });
      mutate((value) => {
        const account = value.accounts.find((item) => item.id === current.id);
        if (account) account.status = "active";
      });
    } catch (error) {
      alert(`Could not open isolated account window: ${String(error)}`);
    }
  });
}

function add() {
  const name = prompt("Workspace name");
  if (!name?.trim()) return;
  mutate((value) => {
    const id = crypto.randomUUID();
    value.accounts.push({
      id,
      name: name.trim().slice(0, 40),
      status: "sleeping",
      pinned: false,
      createdAt: Date.now(),
    });
    value.selected = id;
  });
}

async function refreshRouteStatus() {
  if (!isTauri) return;
  try {
    if (isAndroid) {
      const status = await invoke<{ phase: string; profileId: string | null }>("plugin:wireguard|status");
      routeStatus = { generation: routeStatus.generation, phase: status.phase, profileId: status.profileId, directIp: null, exitIp: null, error: null };
    } else {
      routeStatus = await invoke<RouteStatus>("get_route_status");
    }
    draw();
  } catch (error) {
    console.warn("Could not read VPN route status", error);
  }
}

async function refreshVpnProfiles() {
  if (!isTauri) return;
  try {
    if (isAndroid) {
      const result = await invoke<{ profiles: { id: string; name: string }[] }>("plugin:wireguard|listProfiles");
      vpnProfiles = result.profiles.map((profile) => ({ id: profile.id, name: profile.name, endpointHost: "Android profile", endpointPort: 0, addressCount: 0, dnsServers: [], fullTunnel: true, hasPresharedKey: false, mtu: null, persistentKeepalive: 0 }));
    } else {
      vpnProfiles = await invoke<WireGuardProfile[]>("list_wireguard_profiles");
    }
    draw();
  } catch (error) {
    console.warn("Could not load encrypted VPN profile metadata", error);
  }
}

draw();
void refreshVpnProfiles();
void refreshRouteStatus();
window.setInterval(() => void refreshRouteStatus(), 5000);
