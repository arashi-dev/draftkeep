import { useCallback, useEffect, useRef, useState } from "react";
import {
  Activity,
  Database,
  Download,
  Flame,
  History,
  Monitor,
  Moon,
  Pause,
  Play,
  Shield,
  Sun,
  Trash2,
} from "lucide-react";
import {
  api,
  type AppConfig,
  type AppStatus,
  type PlatformCapabilities,
  type PrivacyConfig,
  type ThemeMode,
  type UpdateState,
} from "@/lib/tauri";
import { useThemeSync } from "@/lib/theme";
import { cn } from "@/lib/utils";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from "@/components/ui/alert-dialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { ToastProvider, useToast } from "@/components/ui/toast";
import { DiagnosticsTab } from "./DiagnosticsTab";
import { HistoryTab } from "./HistoryTab";
import { PrivacyTab } from "./PrivacyTab";
import { StorageTab } from "./StorageTab";
import { UpdatesTab } from "./UpdatesTab";

type TabId = "history" | "privacy" | "storage" | "diagnostics" | "updates";

const NAV_ITEMS: { id: TabId; label: string; icon: typeof History }[] = [
  { id: "history", label: "History", icon: History },
  { id: "privacy", label: "Privacy Gate", icon: Shield },
  { id: "storage", label: "Storage & Hotkeys", icon: Database },
  { id: "diagnostics", label: "Diagnostics", icon: Activity },
  { id: "updates", label: "Updates", icon: Download },
];

const THEME_OPTIONS: { mode: ThemeMode; label: string; icon: typeof Sun }[] = [
  { mode: "system", label: "System", icon: Monitor },
  { mode: "light", label: "Light", icon: Sun },
  { mode: "dark", label: "Dark", icon: Moon },
];

function SettingsShell() {
  const toast = useToast();
  const [activeTab, setActiveTab] = useState<TabId>("history");
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [capabilities, setCapabilities] = useState<PlatformCapabilities | null>(null);
  const [updateState, setUpdateState] = useState<UpdateState | null>(null);
  const [refreshSignal, setRefreshSignal] = useState(0);
  const latestThemeRef = useRef<ThemeMode>("system");

  const handleModeSynced = useCallback((mode: ThemeMode) => {
    latestThemeRef.current = mode;
    setConfig((prev) => (prev ? { ...prev, theme: mode } : prev));
  }, []);

  const { theme, setTheme } = useThemeSync(handleModeSynced);

  const loadStatus = useCallback(async () => {
    try {
      const next = await api.getStatus();
      setStatus(next);
    } catch (err) {
      toast.push(String(err), "error");
    }
  }, [toast]);

  const loadConfig = useCallback(async () => {
    try {
      const next = await api.getConfig();
      latestThemeRef.current = next.theme;
      setConfig(next);
    } catch (err) {
      toast.push(String(err), "error");
    }
  }, [toast]);

  const loadUpdateState = useCallback(async () => {
    try {
      const next = await api.getUpdateState();
      setUpdateState(next);
    } catch {
      // Ignore transient load failures.
    }
  }, []);

  useEffect(() => {
    void loadStatus();
    void loadConfig();
    void loadUpdateState();
    api
      .getPlatformCapabilities()
      .then(setCapabilities)
      .catch(() => {});

    api
      .takePendingSettingsTab()
      .then((tab) => {
        if (
          tab === "history" ||
          tab === "privacy" ||
          tab === "storage" ||
          tab === "diagnostics" ||
          tab === "updates"
        ) {
          setActiveTab(tab);
        }
      })
      .catch(() => {});

    let unlistenStatus: (() => void) | undefined;
    let unlistenUpdate: (() => void) | undefined;
    let unlistenNav: (() => void) | undefined;

    api
      .onStatusChanged((next) => {
        setStatus(next);
      })
      .then((fn) => {
        unlistenStatus = fn;
      })
      .catch(() => {});

    api
      .onUpdateStateChanged((next) => {
        setUpdateState(next);
      })
      .then((fn) => {
        unlistenUpdate = fn;
      })
      .catch(() => {});

    api
      .onSettingsNavigate((tab) => {
        if (
          tab === "history" ||
          tab === "privacy" ||
          tab === "storage" ||
          tab === "diagnostics" ||
          tab === "updates"
        ) {
          setActiveTab(tab);
        }
      })
      .then((fn) => {
        unlistenNav = fn;
      })
      .catch(() => {});

    return () => {
      unlistenStatus?.();
      unlistenUpdate?.();
      unlistenNav?.();
    };
  }, [loadConfig, loadStatus, loadUpdateState]);

  const handleThemePick = async (mode: ThemeMode) => {
    try {
      const saved = await setTheme(mode);
      latestThemeRef.current = saved;
      setConfig((prev) => (prev ? { ...prev, theme: saved } : prev));
    } catch (err) {
      toast.push(`Could not save theme: ${String(err)}`, "error");
    }
  };

  const handleTogglePause = async () => {
    try {
      const next = await api.setPaused(!status?.paused);
      setStatus(next);
      toast.push(next.paused ? "Capture paused." : "Capture resumed.");
    } catch (err) {
      toast.push(String(err), "error");
    }
  };

  const handleWipeRecent = async () => {
    try {
      const count = await api.wipeRecent(5);
      setRefreshSignal((n) => n + 1);
      await loadStatus();
      toast.push(`Wiped ${count} entries from the last 5 minutes.`);
    } catch (err) {
      toast.push(String(err), "error");
    }
  };

  const handleWipeAll = async () => {
    try {
      const count = await api.wipeAll();
      setRefreshSignal((n) => n + 1);
      await loadStatus();
      toast.push(`Wiped all history (${count} entries deleted).`);
    } catch (err) {
      toast.push(String(err), "error");
    }
  };

  const savePrivacy = async (nextPrivacy: PrivacyConfig) => {
    if (!config) return;
    const payload: AppConfig = {
      ...config,
      theme: latestThemeRef.current,
      privacy: nextPrivacy,
    };
    const saved = await api.updateConfig(payload);
    setConfig(saved);
    latestThemeRef.current = saved.theme;
    await loadStatus();
    toast.push("Privacy rules saved and applied immediately.");
  };

  const saveStorage = async (
    fields: Pick<
      AppConfig,
      | "idle_timeout_secs"
      | "shrink_min_chars"
      | "shrink_ratio_percent"
      | "retention_days"
      | "max_entries_per_app"
      | "max_db_size_mb"
      | "summon_hotkey"
      | "pause_hotkey"
      | "autostart"
      | "android_floating_pill_enabled"
      | "android_pill_excluded_apps"
    >
  ) => {
    if (!config) return;
    const payload: AppConfig = {
      ...config,
      ...fields,
      theme: latestThemeRef.current,
    };
    const saved = await api.updateConfig(payload);
    setConfig(saved);
    latestThemeRef.current = saved.theme;
    await loadStatus();
    toast.push("Settings saved and applied immediately.");
  };

  const handleCheckForUpdates = async () => {
    try {
      const next = await api.checkForUpdate();
      setUpdateState(next);
      if (next.phase === "available" && next.available_version) {
        toast.push(`Update v${next.available_version} is available.`, "info");
      } else if (next.phase === "up_to_date") {
        toast.push(`DraftKeep v${next.current_version} is up to date.`);
      }
    } catch (err) {
      toast.push(String(err), "error");
    }
  };

  const handleInstallUpdate = async () => {
    try {
      const next = await api.installUpdate();
      setUpdateState(next);
    } catch (err) {
      toast.push(String(err), "error");
    }
  };

  const handleOpenReleasePage = async (url?: string | null) => {
    try {
      await api.openReleasePage(url);
    } catch (err) {
      toast.push(String(err), "error");
    }
  };

  const handleToggleAutoCheckUpdates = async (enabled: boolean) => {
    if (!config) return;
    try {
      const payload: AppConfig = {
        ...config,
        theme: latestThemeRef.current,
        auto_check_updates: enabled,
      };
      const saved = await api.updateConfig(payload);
      setConfig(saved);
      toast.push(
        enabled
          ? "Automatic update checks enabled."
          : "Automatic update checks disabled."
      );
    } catch (err) {
      toast.push(`Could not save update preference: ${String(err)}`, "error");
    }
  };

  const hasUpdateNotice =
    updateState?.phase === "available" ||
    updateState?.phase === "downloading" ||
    updateState?.phase === "installing";

  return (
    <div className="grid h-screen w-screen grid-cols-[228px_1fr] overflow-hidden bg-background text-foreground">
      <aside className="flex h-full flex-col border-r border-border bg-sidebar p-3">
        <div className="space-y-2 px-1.5 pb-3 pt-1">
          <div className="flex items-center justify-between gap-2">
            <span className="text-sm font-semibold tracking-tight">
              DraftKeep
            </span>
            {updateState?.current_version && (
              <span className="font-mono text-[10px] text-muted-foreground">
                v{updateState.current_version}
              </span>
            )}
          </div>
          <Badge variant={status?.paused ? "warning" : "success"}>
            <span
              className={cn(
                "size-1.5 rounded-full",
                status?.paused ? "bg-warning" : "bg-success"
              )}
            />
            {status ? (status.paused ? "Paused" : "Active") : "Loading..."}
          </Badge>
        </div>

        <Separator className="mb-3" />

        <nav aria-label="Settings sections" className="flex flex-1 flex-col gap-1">
          {NAV_ITEMS.map(({ id, label, icon: Icon }) => {
            const active = activeTab === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => {
                  setActiveTab(id);
                  if (id === "history") setRefreshSignal((n) => n + 1);
                  if (id === "storage") void loadConfig();
                  if (id === "diagnostics") void loadStatus();
                }}
                className={cn(
                  "flex items-center gap-2 rounded-md px-2.5 py-2 text-xs font-medium transition-colors cursor-pointer",
                  active
                    ? "bg-accent text-foreground"
                    : "text-muted-foreground hover:bg-accent/60 hover:text-foreground"
                )}
              >
                <Icon className="size-3.5 shrink-0" />
                <span className="flex-1 text-left">{label}</span>
                {id === "updates" && hasUpdateNotice && (
                  <span
                    aria-label="Update available"
                    className="size-2 shrink-0 rounded-full bg-success"
                  />
                )}
              </button>
            );
          })}
        </nav>

        <Separator className="my-3" />

        <div className="space-y-3">
          {/* 3-way immediate theme switcher */}
          <div className="space-y-1.5">
            <div className="px-1 text-[10px] font-medium uppercase tracking-wider text-muted-foreground">
              Theme
            </div>
            <div
              role="group"
              aria-label="Theme preference"
              className="grid grid-cols-3 gap-0.5 rounded-md border border-border bg-background p-0.5"
            >
              {THEME_OPTIONS.map(({ mode, label, icon: Icon }) => {
                const selected = theme === mode;
                return (
                  <button
                    key={mode}
                    type="button"
                    aria-pressed={selected}
                    onClick={() => void handleThemePick(mode)}
                    className={cn(
                      "flex items-center justify-center gap-1 rounded-[5px] px-1.5 py-1 text-[10px] font-medium transition-colors cursor-pointer",
                      selected
                        ? "bg-secondary text-foreground shadow-xs"
                        : "text-muted-foreground hover:text-foreground"
                    )}
                  >
                    <Icon className="size-3" />
                    <span>{label}</span>
                  </button>
                );
              })}
            </div>
          </div>

          <div className="flex flex-col gap-1.5">
            <Button
              variant="outline"
              className="w-full justify-start"
              onClick={() => void handleTogglePause()}
            >
              {status?.paused ? <Play /> : <Pause />}
              {status?.paused ? "Resume Capture" : "Pause Capture"}
            </Button>

            <Button
              variant="warn-soft"
              className="w-full justify-start"
              onClick={() => void handleWipeRecent()}
            >
              <Flame />
              Wipe Last 5 Min
            </Button>

            <AlertDialog>
              <AlertDialogTrigger asChild>
                <Button variant="destructive-soft" className="w-full justify-start">
                  <Trash2 />
                  Wipe All History
                </Button>
              </AlertDialogTrigger>
              <AlertDialogContent>
                <AlertDialogHeader>
                  <AlertDialogTitle>Wipe all typing history?</AlertDialogTitle>
                  <AlertDialogDescription>
                    This permanently deletes every recovered draft and snapshot from the encrypted database, including pinned entries, clears in-memory draft buffers, rebuilds the search index, and truncates the WAL. This cannot be undone.
                  </AlertDialogDescription>
                </AlertDialogHeader>
                <AlertDialogFooter>
                  <AlertDialogCancel>Cancel</AlertDialogCancel>
                  <AlertDialogAction onClick={() => void handleWipeAll()}>
                    Wipe Everything
                  </AlertDialogAction>
                </AlertDialogFooter>
              </AlertDialogContent>
            </AlertDialog>
          </div>
        </div>
      </aside>

      <main className="h-full min-w-0 overflow-y-auto p-6">
        {activeTab === "history" && (
          <HistoryTab
            refreshSignal={refreshSignal}
            onDataChanged={() => void loadStatus()}
          />
        )}
        {activeTab === "privacy" && (
          <PrivacyTab config={config} onSave={savePrivacy} />
        )}
        {activeTab === "storage" && (
          <StorageTab
            config={config}
            capabilities={capabilities}
            onSave={saveStorage}
          />
        )}
        {activeTab === "diagnostics" && (
          <DiagnosticsTab
            status={status}
            onRefresh={() => void loadStatus()}
          />
        )}
        {activeTab === "updates" && (
          <UpdatesTab
            state={updateState}
            autoCheckEnabled={config?.auto_check_updates ?? updateState?.auto_check_updates ?? true}
            onCheck={handleCheckForUpdates}
            onInstall={handleInstallUpdate}
            onOpenReleasePage={handleOpenReleasePage}
            onToggleAutoCheck={handleToggleAutoCheckUpdates}
          />
        )}
      </main>
    </div>
  );
}

export function SettingsApp() {
  return (
    <ToastProvider>
      <SettingsShell />
    </ToastProvider>
  );
}
