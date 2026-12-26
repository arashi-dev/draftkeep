const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const toastEl = document.getElementById("global-toast");
const sidebarStatus = document.getElementById("sidebar-status");
const pauseBtn = document.getElementById("toggle-pause-btn");

let currentConfig = null;
let currentStatus = null;
let selectedEntryId = null;

function toast(msg, isError = false) {
  toastEl.textContent = msg;
  toastEl.className = isError ? "toast error" : "toast";
  clearTimeout(toast._timer);
  toast._timer = setTimeout(() => toastEl.classList.add("hidden"), 4000);
}

function rulesToText(rules) {
  return (rules || []).map((r) => `${r.field || "any"}:${r.pattern}`).join("\n");
}

function parseRules(raw) {
  return raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean)
    .map((line) => {
      const idx = line.indexOf(":");
      if (idx > 0) {
        const prefix = line.slice(0, idx).trim();
        const rest = line.slice(idx + 1).trim();
        if (["any", "app_id", "process_name", "window_title"].includes(prefix)) {
          return { field: prefix, pattern: rest };
        }
      }
      return { field: "any", pattern: line };
    });
}

function formatBytes(bytes) {
  if (!bytes) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let i = 0;
  let val = bytes;
  while (val >= 1024 && i < units.length - 1) {
    val /= 1024;
    i++;
  }
  return `${val.toFixed(i === 0 ? 0 : 2)} ${units[i]}`;
}

function formatTime(ms) {
  return new Date(ms).toLocaleString();
}

// Tabs
document.querySelectorAll(".nav-btn").forEach((btn) => {
  btn.addEventListener("click", () => {
    document.querySelectorAll(".nav-btn").forEach((b) => b.classList.remove("active"));
    document.querySelectorAll(".tab").forEach((t) => t.classList.remove("active"));
    btn.classList.add("active");
    document.getElementById(`tab-${btn.dataset.tab}`).classList.add("active");
    if (btn.dataset.tab === "history") loadHistory();
    if (btn.dataset.tab === "diagnostics") loadStatus();
  });
});

async function loadStatus() {
  try {
    currentStatus = await invoke("get_status");
    sidebarStatus.textContent = currentStatus.paused ? "Paused" : "Active";
    sidebarStatus.className = currentStatus.paused ? "status-badge paused" : "status-badge";
    pauseBtn.textContent = currentStatus.paused ? "Resume Capture" : "Pause Capture";
    renderDiagnostics(currentStatus);
  } catch (err) {
    toast(String(err), true);
  }
}

function renderDiagnostics(st) {
  const banners = document.getElementById("diag-banners");
  banners.innerHTML = "";
  if (st.storage_error) {
    const d = document.createElement("div");
    d.className = "banner-warn";
    d.textContent = `Encrypted storage error (capture paused, refusing plaintext fallback): ${st.storage_error}`;
    banners.appendChild(d);
  }
  if (st.platform_status?.mode === "accessibility_only") {
    const d = document.createElement("div");
    d.className = "banner-warn";
    d.textContent =
      "Running in Accessibility-only mode (no global hook fallback). On Linux Wayland v1 this requires zero elevated permissions.";
    banners.appendChild(d);
  }
  if (st.config_notice) {
    const d = document.createElement("div");
    d.className = "banner-warn";
    d.textContent = st.config_notice;
    banners.appendChild(d);
  }

  const grid = document.getElementById("diag-grid");
  grid.innerHTML = "";
  const cards = [
    ["Platform", `${st.platform_status?.platform || "?"} (${st.platform_status?.session || "?"})`],
    ["Capture Mode", st.platform_status?.mode || "inactive"],
    ["Total Entries", st.stats ? String(st.stats.total_entries) : "—"],
    ["Live Drafts", st.stats ? String(st.stats.live_entries) : "—"],
    ["Pinned Entries", st.stats ? String(st.stats.pinned_entries) : "—"],
    ["Encrypted DB Size", st.stats ? formatBytes(st.stats.db_size_bytes) : "—"],
    ["Cipher Engine", st.stats?.cipher_version || "Unavailable"],
    ["Recovered on Startup", String(st.startup_recovered ?? 0)],
  ];
  cards.forEach(([label, val]) => {
    const c = document.createElement("div");
    c.className = "diag-card";
    const l = document.createElement("div");
    l.className = "diag-label";
    l.textContent = label;
    const v = document.createElement("div");
    v.className = "diag-value";
    v.textContent = val;
    c.appendChild(l);
    c.appendChild(v);
    grid.appendChild(c);
  });

  const perms = document.getElementById("diag-perms");
  perms.innerHTML = "";
  (st.platform_status?.permissions || []).forEach((p) => {
    const c = document.createElement("div");
    c.className = "perm-card";
    c.innerHTML = `<strong></strong> — <span></span><div class="muted" style="margin:4px 0 0 0;"></div>`;
    c.querySelector("strong").textContent = p.name;
    c.querySelector("span").textContent = p.state;
    c.querySelector("div").textContent = p.guidance;
    perms.appendChild(c);
  });

  const notices = document.getElementById("diag-notices");
  notices.innerHTML = "";
  const allNotices = [...(st.platform_status?.notices || [])];
  if (allNotices.length === 0) {
    const li = document.createElement("li");
    li.textContent = "No warnings or degraded-mode notices.";
    notices.appendChild(li);
  } else {
    allNotices.forEach((n) => {
      const li = document.createElement("li");
      li.textContent = n;
      notices.appendChild(li);
    });
  }
}

async function loadHistory() {
  const query = document.getElementById("hist-query").value || "";
  const appId = document.getElementById("hist-app").value.trim() || null;
  const pinnedOnly = document.getElementById("hist-pinned").checked;
  const listEl = document.getElementById("hist-list");
  listEl.innerHTML = "";
  try {
    const rows = await invoke("search_entries", {
      query,
      filters: { app_id: appId, pinned_only: pinnedOnly, since_ms: null, until_ms: null },
      limit: 200,
      offset: 0,
    });
    if (rows.length === 0) {
      const li = document.createElement("li");
      li.className = "hist-item muted";
      li.textContent = "No entries match your filter.";
      listEl.appendChild(li);
      clearDetail();
      return;
    }
    rows.forEach((item) => {
      const li = document.createElement("li");
      li.className = "hist-item" + (item.id === selectedEntryId ? " selected" : "");
      const meta = document.createElement("div");
      meta.className = "hist-item-meta";
      const appSpan = document.createElement("span");
      appSpan.className = "hist-item-app";
      appSpan.textContent = `${item.app_id}${item.is_pinned ? " [Pinned]" : ""}${item.is_live ? " [Live]" : ""}`;
      const timeSpan = document.createElement("span");
      timeSpan.textContent = formatTime(item.updated_at_ms);
      meta.appendChild(appSpan);
      meta.appendChild(timeSpan);
      const prev = document.createElement("div");
      prev.className = "hist-item-preview";
      prev.textContent = item.preview;
      li.appendChild(meta);
      li.appendChild(prev);
      li.addEventListener("click", () => selectEntry(item.id));
      listEl.appendChild(li);
    });
  } catch (err) {
    toast(String(err), true);
  }
}

function clearDetail() {
  selectedEntryId = null;
  document.getElementById("hist-detail-meta").textContent = "Select an entry to inspect or copy.";
  document.getElementById("hist-detail-text").textContent = "";
  document.getElementById("hist-detail-actions").classList.add("hidden");
}

async function selectEntry(id) {
  selectedEntryId = id;
  try {
    const d = await invoke("get_entry", { id });
    if (!d) {
      clearDetail();
      return;
    }
    document.getElementById("hist-detail-meta").textContent =
      `${d.app_id} (${d.process_name})  |  ${d.window_title || "(untitled)"}  |  ${formatTime(d.updated_at_ms)}  |  ${d.verification}${d.boundary_reason ? "  |  " + d.boundary_reason : ""}`;
    document.getElementById("hist-detail-text").textContent = d.content;
    document.getElementById("detail-pin").textContent = d.is_pinned ? "Unpin" : "Pin";
    document.getElementById("detail-pin").dataset.pinned = d.is_pinned ? "1" : "0";
    document.getElementById("hist-detail-actions").classList.remove("hidden");
    await loadHistory();
  } catch (err) {
    toast(String(err), true);
  }
}

async function loadConfig() {
  try {
    currentConfig = await invoke("get_config");
    const p = currentConfig.privacy;
    document.getElementById("cfg-policy-mode").value = p.policy_mode;
    document.getElementById("cfg-excl-pw").checked = p.exclude_password_managers;
    document.getElementById("cfg-excl-term").checked = p.exclude_terminals;
    document.getElementById("cfg-excl-incog").checked = p.exclude_incognito_windows;
    document.getElementById("cfg-allow-unverified").checked = p.allow_unverified_fallback;
    document.getElementById("cfg-blocklist").value = rulesToText(p.explicit_blocklist);
    document.getElementById("cfg-fallback-allow").value = rulesToText(p.fallback_allowlist);
    document.getElementById("cfg-global-allow").value = rulesToText(p.global_allowlist);
    document.getElementById("cfg-pw-rules").value = rulesToText(p.password_manager_rules);
    document.getElementById("cfg-term-rules").value = rulesToText(p.terminal_rules);
    document.getElementById("cfg-incog-rules").value = rulesToText(p.incognito_rules);

    document.getElementById("cfg-idle").value = currentConfig.idle_timeout_secs;
    document.getElementById("cfg-shrink-min").value = currentConfig.shrink_min_chars;
    document.getElementById("cfg-shrink-ratio").value = currentConfig.shrink_ratio_percent;
    document.getElementById("cfg-retention").value = currentConfig.retention_days;
    document.getElementById("cfg-max-mb").value = currentConfig.max_db_size_mb;
    document.getElementById("cfg-summon-hotkey").value = currentConfig.summon_hotkey;
    document.getElementById("cfg-pause-hotkey").value = currentConfig.pause_hotkey;
    document.getElementById("cfg-autostart").checked = currentConfig.autostart;
  } catch (err) {
    toast(String(err), true);
  }
}

async function saveConfigFromForms(errorElId) {
  const errEl = document.getElementById(errorElId);
  errEl.textContent = "";
  const next = {
    version: currentConfig?.version || 1,
    privacy: {
      policy_mode: document.getElementById("cfg-policy-mode").value,
      exclude_password_managers: document.getElementById("cfg-excl-pw").checked,
      exclude_terminals: document.getElementById("cfg-excl-term").checked,
      exclude_incognito_windows: document.getElementById("cfg-excl-incog").checked,
      allow_unverified_fallback: document.getElementById("cfg-allow-unverified").checked,
      explicit_blocklist: parseRules(document.getElementById("cfg-blocklist").value),
      fallback_allowlist: parseRules(document.getElementById("cfg-fallback-allow").value),
      global_allowlist: parseRules(document.getElementById("cfg-global-allow").value),
      password_manager_rules: parseRules(document.getElementById("cfg-pw-rules").value),
      terminal_rules: parseRules(document.getElementById("cfg-term-rules").value),
      incognito_rules: parseRules(document.getElementById("cfg-incog-rules").value),
    },
    idle_timeout_secs: Number(document.getElementById("cfg-idle").value),
    shrink_min_chars: Number(document.getElementById("cfg-shrink-min").value),
    shrink_ratio_percent: Number(document.getElementById("cfg-shrink-ratio").value),
    retention_days: Number(document.getElementById("cfg-retention").value),
    max_db_size_mb: Number(document.getElementById("cfg-max-mb").value),
    summon_hotkey: document.getElementById("cfg-summon-hotkey").value.trim(),
    pause_hotkey: document.getElementById("cfg-pause-hotkey").value.trim(),
    autostart: document.getElementById("cfg-autostart").checked,
  };
  try {
    currentConfig = await invoke("update_config", { config: next });
    toast("Settings saved and applied immediately.");
    await loadStatus();
  } catch (err) {
    errEl.textContent = String(err);
  }
}

document.getElementById("hist-refresh").addEventListener("click", loadHistory);
document.getElementById("hist-query").addEventListener("input", loadHistory);
document.getElementById("hist-app").addEventListener("input", loadHistory);
document.getElementById("hist-pinned").addEventListener("change", loadHistory);

document.getElementById("detail-copy").addEventListener("click", async () => {
  if (!selectedEntryId) return;
  try {
    await invoke("copy_entry", { id: selectedEntryId });
    toast("Copied to clipboard.");
  } catch (err) {
    toast(String(err), true);
  }
});

document.getElementById("detail-pin").addEventListener("click", async () => {
  if (!selectedEntryId) return;
  const currentlyPinned = document.getElementById("detail-pin").dataset.pinned === "1";
  try {
    await invoke("set_entry_pinned", { id: selectedEntryId, pinned: !currentlyPinned });
    await selectEntry(selectedEntryId);
  } catch (err) {
    toast(String(err), true);
  }
});

document.getElementById("detail-delete").addEventListener("click", async () => {
  if (!selectedEntryId) return;
  try {
    await invoke("delete_entry", { id: selectedEntryId });
    clearDetail();
    await loadHistory();
    await loadStatus();
    toast("Entry deleted.");
  } catch (err) {
    toast(String(err), true);
  }
});

document.getElementById("save-privacy-btn").addEventListener("click", () => saveConfigFromForms("privacy-error"));
document.getElementById("save-storage-btn").addEventListener("click", () => saveConfigFromForms("storage-error"));

pauseBtn.addEventListener("click", async () => {
  try {
    await invoke("set_paused", { paused: !currentStatus?.paused });
    await loadStatus();
  } catch (err) {
    toast(String(err), true);
  }
});

document.getElementById("wipe-recent-btn").addEventListener("click", async () => {
  try {
    const count = await invoke("wipe_recent", { minutes: 5 });
    clearDetail();
    await loadHistory();
    await loadStatus();
    toast(`Wiped ${count} entries from the last 5 minutes.`);
  } catch (err) {
    toast(String(err), true);
  }
});

document.getElementById("wipe-all-btn").addEventListener("click", async () => {
  if (!window.confirm("Permanently delete ALL typing history including pinned entries?")) {
    return;
  }
  try {
    const count = await invoke("wipe_all");
    clearDetail();
    await loadHistory();
    await loadStatus();
    toast(`Wiped all history (${count} entries deleted).`);
  } catch (err) {
    toast(String(err), true);
  }
});

listen("status-changed", (ev) => {
  currentStatus = ev.payload;
  sidebarStatus.textContent = currentStatus.paused ? "Paused" : "Active";
  sidebarStatus.className = currentStatus.paused ? "status-badge paused" : "status-badge";
  pauseBtn.textContent = currentStatus.paused ? "Resume Capture" : "Pause Capture";
});

loadStatus();
loadConfig();
loadHistory();
