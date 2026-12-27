import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

export type ThemeMode = "system" | "light" | "dark";
export type PolicyMode = "tiered" | "blocklist_only" | "allowlist_only";
export type MatchField = "app_id" | "process_name" | "window_title" | "any";

export interface RulePattern {
  field: MatchField;
  pattern: string;
}

export interface PrivacyConfig {
  policy_mode: PolicyMode;
  exclude_password_managers: boolean;
  exclude_terminals: boolean;
  exclude_incognito_windows: boolean;
  allow_unverified_fallback: boolean;
  explicit_blocklist: RulePattern[];
  fallback_allowlist: RulePattern[];
  global_allowlist: RulePattern[];
  password_manager_rules: RulePattern[];
  terminal_rules: RulePattern[];
  incognito_rules: RulePattern[];
}

export interface AppConfig {
  version: number;
  theme: ThemeMode;
  privacy: PrivacyConfig;
  idle_timeout_secs: number;
  shrink_min_chars: number;
  shrink_ratio_percent: number;
  retention_days: number;
  max_entries_per_app: number;
  max_db_size_mb: number;
  autostart: boolean;
  auto_check_updates: boolean;
  summon_hotkey: string;
  pause_hotkey: string;
  android_floating_pill_enabled: boolean;
  android_pill_excluded_apps: RulePattern[];
}

export interface PlatformCapabilities {
  is_mobile: boolean;
  platform: string;
  supports_hotkeys: boolean;
  supports_autostart: boolean;
  supports_tray: boolean;
  supports_floating_pill: boolean;
  supports_self_update: boolean;
}

export interface SearchFilters {
  app_id: string | null;
  pinned_only: boolean;
  since_ms: number | null;
  until_ms: number | null;
}

export interface EntrySummary {
  id: number;
  app_id: string;
  process_name: string;
  window_title: string;
  preview: string;
  char_count: number;
  verification: string;
  is_live: boolean;
  boundary_reason: string | null;
  is_pinned: boolean;
  created_at_ms: number;
  updated_at_ms: number;
}

export interface EntryDetail {
  id: number;
  context_key: string;
  app_id: string;
  process_name: string;
  window_title: string;
  content: string;
  verification: string;
  is_live: boolean;
  boundary_reason: string | null;
  is_pinned: boolean;
  created_at_ms: number;
  updated_at_ms: number;
}

export interface StorageStats {
  total_entries: number;
  live_entries: number;
  pinned_entries: number;
  db_size_bytes: number;
  cipher_version: string;
}

export type CaptureMode = "hybrid_full" | "accessibility_only" | "inactive";
export type PermissionState =
  | "granted"
  | "missing"
  | "not_required"
  | "unknown";

export interface PermissionEntry {
  name: string;
  state: PermissionState;
  guidance: string;
}

export interface PlatformStatus {
  platform: string;
  session: string;
  mode: CaptureMode;
  permissions: PermissionEntry[];
  notices: string[];
}

export interface AppStatus {
  paused: boolean;
  platform_status: PlatformStatus;
  storage_error: string | null;
  config_notice: string | null;
  startup_recovered: number;
  stats: StorageStats | null;
}

export type UpdatePhase =
  | "idle"
  | "checking"
  | "up_to_date"
  | "available"
  | "downloading"
  | "installing"
  | "error";

export interface UpdateState {
  current_version: string;
  auto_check_updates: boolean;
  self_update_supported: boolean;
  phase: UpdatePhase;
  available_version: string | null;
  release_date: string | null;
  release_notes: string | null;
  release_url: string | null;
  downloaded_bytes: number;
  total_bytes: number | null;
  last_checked_ms: number | null;
  error: string | null;
}

export const api = {
  getPlatformCapabilities(): Promise<PlatformCapabilities> {
    return invoke("get_platform_capabilities");
  },
  searchEntries(
    query: string,
    filters: SearchFilters,
    limit: number,
    offset: number
  ): Promise<EntrySummary[]> {
    return invoke("search_entries", { query, filters, limit, offset });
  },
  getEntry(id: number): Promise<EntryDetail | null> {
    return invoke("get_entry", { id });
  },
  copyEntry(id: number): Promise<void> {
    return invoke("copy_entry", { id });
  },
  setEntryPinned(id: number, pinned: boolean): Promise<boolean> {
    return invoke("set_entry_pinned", { id, pinned });
  },
  deleteEntry(id: number): Promise<boolean> {
    return invoke("delete_entry", { id });
  },
  wipeRecent(minutes: number): Promise<number> {
    return invoke("wipe_recent", { minutes });
  },
  wipeAll(): Promise<number> {
    return invoke("wipe_all");
  },
  getStatus(): Promise<AppStatus> {
    return invoke("get_status");
  },
  setPaused(paused: boolean): Promise<AppStatus> {
    return invoke("set_paused", { paused });
  },
  setTheme(theme: ThemeMode): Promise<ThemeMode> {
    return invoke("set_theme", { theme });
  },
  getConfig(): Promise<AppConfig> {
    return invoke("get_config");
  },
  updateConfig(config: AppConfig): Promise<AppConfig> {
    return invoke("update_config", { config });
  },
  getUpdateState(): Promise<UpdateState> {
    return invoke("get_update_state");
  },
  checkForUpdate(): Promise<UpdateState> {
    return invoke("check_for_update");
  },
  installUpdate(): Promise<UpdateState> {
    return invoke("install_update");
  },
  openReleasePage(url?: string | null): Promise<void> {
    return invoke("open_release_page", { url: url ?? null });
  },
  openSettingsUpdates(): Promise<void> {
    return invoke("open_settings_updates");
  },
  takePendingSettingsTab(): Promise<string | null> {
    return invoke("take_pending_settings_tab");
  },
  takePendingSharedText(): Promise<string | null> {
    return invoke("take_pending_shared_text");
  },
  openAccessibilitySettings(): Promise<void> {
    return invoke("open_accessibility_settings");
  },
  openAppDetailsSettings(): Promise<void> {
    return invoke("open_app_details_settings");
  },
  openBatterySettings(): Promise<void> {
    return invoke("open_battery_settings");
  },
  hideCurrentWindow(): Promise<void> {
    return getCurrentWindow().hide();
  },
  onOverlayOpened(handler: () => void): Promise<UnlistenFn> {
    return listen("overlay-opened", () => handler());
  },
  onStatusChanged(handler: (status: AppStatus) => void): Promise<UnlistenFn> {
    return listen<AppStatus>("status-changed", (ev) => handler(ev.payload));
  },
  onThemeChanged(handler: (theme: ThemeMode) => void): Promise<UnlistenFn> {
    return listen<ThemeMode>("theme-changed", (ev) => handler(ev.payload));
  },
  onUpdateStateChanged(
    handler: (state: UpdateState) => void
  ): Promise<UnlistenFn> {
    return listen<UpdateState>("update-state-changed", (ev) =>
      handler(ev.payload)
    );
  },
  onSettingsNavigate(handler: (tab: string) => void): Promise<UnlistenFn> {
    return listen<string>("settings-navigate", (ev) => handler(ev.payload));
  },
  onSharedTextReceived(handler: (text: string) => void): Promise<UnlistenFn> {
    return listen<string>("shared-text-received", (ev) => handler(ev.payload));
  },
};
