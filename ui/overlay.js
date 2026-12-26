const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { getCurrentWindow } = window.__TAURI__.window;

const searchInput = document.getElementById("search-input");
const resultsEl = document.getElementById("results");
const previewEl = document.getElementById("preview");
const previewMetaEl = document.getElementById("preview-meta");
const previewTextEl = document.getElementById("preview-text");
const statusPill = document.getElementById("status-pill");
const bannerEl = document.getElementById("banner");

let items = [];
let selectedIndex = 0;
let searchTimer = null;

function formatRelativeTime(ms) {
  const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (diffSec < 60) return `${diffSec}s ago`;
  const min = Math.floor(diffSec / 60);
  if (min < 60) return `${min}m ago`;
  const hr = Math.floor(min / 60);
  if (hr < 24) return `${hr}h ago`;
  return `${Math.floor(hr / 24)}d ago`;
}

function showBanner(msg) {
  if (!msg) {
    bannerEl.classList.add("hidden");
    bannerEl.textContent = "";
    return;
  }
  bannerEl.textContent = msg;
  bannerEl.classList.remove("hidden");
}

function updateStatusPill(status) {
  if (!status) return;
  if (status.paused) {
    statusPill.textContent = "Paused";
    statusPill.className = "pill pill-paused";
  } else {
    statusPill.textContent =
      status.platform_status?.mode === "accessibility_only" ? "Active (A11y)" : "Active";
    statusPill.className = "pill pill-active";
  }
  if (status.storage_error) {
    showBanner(`Storage unavailable: ${status.storage_error}`);
  } else {
    showBanner(null);
  }
}

async function refreshStatus() {
  try {
    const status = await invoke("get_status");
    updateStatusPill(status);
  } catch (err) {
    showBanner(String(err));
  }
}

async function runSearch() {
  try {
    const query = searchInput.value || "";
    items = await invoke("search_entries", {
      query,
      filters: {
        app_id: null,
        pinned_only: false,
        since_ms: null,
        until_ms: null,
      },
      limit: 50,
      offset: 0,
    });
    if (selectedIndex >= items.length) {
      selectedIndex = Math.max(0, items.length - 1);
    }
    renderResults();
    await loadPreview();
  } catch (err) {
    showBanner(String(err));
  }
}

function renderResults() {
  resultsEl.innerHTML = "";
  if (items.length === 0) {
    const li = document.createElement("li");
    li.className = "empty-state";
    li.textContent = searchInput.value.trim()
      ? "No matching drafts or snapshots."
      : "No recovered typing yet.";
    resultsEl.appendChild(li);
    previewEl.classList.add("hidden");
    return;
  }

  items.forEach((item, idx) => {
    const li = document.createElement("li");
    li.className = "result-item" + (idx === selectedIndex ? " selected" : "");
    li.setAttribute("role", "option");
    li.setAttribute("aria-selected", idx === selectedIndex ? "true" : "false");

    const top = document.createElement("div");
    top.className = "result-top";

    const meta = document.createElement("div");
    meta.className = "result-meta";

    const app = document.createElement("span");
    app.className = "result-app";
    app.textContent = item.app_id || "app";
    meta.appendChild(app);

    if (item.window_title) {
      const title = document.createElement("span");
      title.className = "result-title";
      title.textContent = item.window_title;
      meta.appendChild(title);
    }

    const right = document.createElement("div");
    right.className = "item-actions";

    const badges = document.createElement("div");
    badges.className = "badges";
    if (item.is_pinned) {
      const b = document.createElement("span");
      b.className = "badge badge-pin";
      b.textContent = "Pinned";
      badges.appendChild(b);
    }
    if (item.is_live) {
      const b = document.createElement("span");
      b.className = "badge badge-live";
      b.textContent = "Live";
      badges.appendChild(b);
    } else if (item.boundary_reason) {
      const b = document.createElement("span");
      b.className = "badge";
      b.textContent = item.boundary_reason;
      badges.appendChild(b);
    }

    const age = document.createElement("span");
    age.className = "badge";
    age.textContent = formatRelativeTime(item.updated_at_ms);
    badges.appendChild(age);
    right.appendChild(badges);

    const pinBtn = document.createElement("button");
    pinBtn.className = "icon-btn";
    pinBtn.textContent = item.is_pinned ? "Unpin" : "Pin";
    pinBtn.addEventListener("click", async (e) => {
      e.stopPropagation();
      await togglePin(item);
    });
    right.appendChild(pinBtn);

    const delBtn = document.createElement("button");
    delBtn.className = "icon-btn danger";
    delBtn.textContent = "Del";
    delBtn.addEventListener("click", async (e) => {
      e.stopPropagation();
      await deleteItem(item);
    });
    right.appendChild(delBtn);

    top.appendChild(meta);
    top.appendChild(right);

    const prev = document.createElement("div");
    prev.className = "result-preview";
    prev.textContent = item.preview;

    li.appendChild(top);
    li.appendChild(prev);

    li.addEventListener("click", async () => {
      selectedIndex = idx;
      renderResults();
      await loadPreview();
      await copyAndHide(item.id);
    });

    resultsEl.appendChild(li);
  });

  const active = resultsEl.children[selectedIndex];
  if (active) {
    active.scrollIntoView({ block: "nearest" });
  }
}

async function loadPreview() {
  const item = items[selectedIndex];
  if (!item) {
    previewEl.classList.add("hidden");
    return;
  }
  try {
    const detail = await invoke("get_entry", { id: item.id });
    if (!detail) {
      previewEl.classList.add("hidden");
      return;
    }
    previewMetaEl.textContent = `${detail.app_id}  |  ${[...detail.content].length} chars  |  ${detail.verification}`;
    previewTextEl.textContent = detail.content;
    previewEl.classList.remove("hidden");
  } catch (err) {
    showBanner(String(err));
  }
}

async function copyAndHide(id) {
  try {
    await invoke("copy_entry", { id });
    await getCurrentWindow().hide();
  } catch (err) {
    showBanner(String(err));
  }
}

async function togglePin(item) {
  try {
    await invoke("set_entry_pinned", { id: item.id, pinned: !item.is_pinned });
    await runSearch();
  } catch (err) {
    showBanner(String(err));
  }
}

async function deleteItem(item) {
  try {
    await invoke("delete_entry", { id: item.id });
    await runSearch();
  } catch (err) {
    showBanner(String(err));
  }
}

async function hideOverlay() {
  await getCurrentWindow().hide();
}

searchInput.addEventListener("input", () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => {
    selectedIndex = 0;
    runSearch();
  }, 60);
});

window.addEventListener("keydown", async (e) => {
  if (e.key === "Escape") {
    e.preventDefault();
    await hideOverlay();
  } else if (e.key === "ArrowDown") {
    e.preventDefault();
    if (items.length > 0) {
      selectedIndex = (selectedIndex + 1) % items.length;
      renderResults();
      await loadPreview();
    }
  } else if (e.key === "ArrowUp") {
    e.preventDefault();
    if (items.length > 0) {
      selectedIndex = (selectedIndex - 1 + items.length) % items.length;
      renderResults();
      await loadPreview();
    }
  } else if (e.key === "Enter") {
    e.preventDefault();
    const item = items[selectedIndex];
    if (item) {
      await copyAndHide(item.id);
    }
  } else if (e.key === "Delete" && document.activeElement !== searchInput) {
    e.preventDefault();
    const item = items[selectedIndex];
    if (item) await deleteItem(item);
  } else if (e.key.toLowerCase() === "p" && (e.ctrlKey || e.metaKey)) {
    e.preventDefault();
    const item = items[selectedIndex];
    if (item) await togglePin(item);
  }
});

window.addEventListener("blur", () => {
  hideOverlay();
});

listen("overlay-opened", async () => {
  searchInput.value = "";
  selectedIndex = 0;
  await refreshStatus();
  await runSearch();
  searchInput.focus();
});

listen("status-changed", (ev) => {
  updateStatusPill(ev.payload);
});

refreshStatus();
runSearch();
