import { useCallback, useEffect, useRef, useState } from "react";
import {
  Activity,
  AlertTriangle,
  BatteryCharging,
  Copy,
  Database,
  Download,
  Flame,
  History,
  Monitor,
  Moon,
  Pause,
  Play,
  Search,
  Settings,
  Shield,
  Sun,
  Trash2,
  X,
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
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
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
import { Card } from "@/components/ui/card";
import { ToastProvider, useToast } from "@/components/ui/toast";
import { DiagnosticsTab } from "@/settings/DiagnosticsTab";
import { PrivacyTab } from "@/settings/PrivacyTab";
import { StorageTab, type StorageFields } from "@/settings/StorageTab";
import { UpdatesTab } from "@/settings/UpdatesTab";
import { MobileHistoryView } from "./MobileHistoryView";

type TabId = "history" | "privacy" | "storage" | "diagnostics" | "updates";

const NAV_ITEMS: { id: TabId; label: string; icon: typeof History }[] = [
  { id: "history", label: "History", icon: History },
  { id: "privacy", label: "Privacy", icon: Shield },
  { id: "storage", label: "Storage", icon: Database },
  { id: "diagnostics", label: "Status", icon: Activity },
  { id: "updates", label: "Updates", icon: Download },
];

const THEME_CYCLE: ThemeMode[] = ["system", "light", "dark"];

function themeIcon(mode: ThemeMode) {
  if (mode === "light") return Sun;
  if (mode === "dark") return Moon;
  return Monitor;
}

function MobileShell() {
  const toast = useToast();
  const [activeTab, setActiveTab] = useState<TabId>("history");
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [capabilities, setCapabilities] = useState<PlatformCapabilities | null>(null);
  const [updateState, setUpdateState] = useState<UpdateState | null>(null);
  const [sharedText, setSharedText] = useState<string | null>(null);
  const [historySeedQuery, setHistorySeedQuery] = useState<string | undefined>(undefined);
  const [refreshSignal, setRefreshSignal] = useState(0);
  const latestThemeRef = useRef<ThemeMode>("system");
  const mainRef = useRef<HTMLElement>(null);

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
      // Ignore transient errors.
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

    api
      .takePendingSharedText()
      .then((txt) => {
        if (txt && txt.trim()) setSharedText(txt);
      })
      .catch(() => {});

    let unlistenStatus: (() => void) | undefined;
    let unlistenUpdate: (() => void) | undefined;
    let unlistenNav: (() => void) | undefined;
    let unlistenShared: (() => void) | undefined;

    api
      .onStatusChanged((next) => setStatus(next))
      .then((fn) => {
        unlistenStatus = fn;
      })
      .catch(() => {});

    api
      .onUpdateStateChanged((next) => setUpdateState(next))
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

    api
      .onSharedTextReceived((txt) => {
        if (txt && txt.trim()) {
          setSharedText(txt);
          setActiveTab("history");
          mainRef.current?.scrollTo({ top: 0 });
        }
      })
      .then((fn) => {
        unlistenShared = fn;
      })
      .catch(() => {});

    const onVisibilityChange = () => {
      if (document.visibilityState === "visible") {
        void loadStatus();
        setRefreshSignal((n) => n + 1);
        api
          .takePendingSharedText()
          .then((txt) => {
            if (txt && txt.trim()) {
              setSharedText(txt);
              setActiveTab("history");
              mainRef.current?.scrollTo({ top: 0 });
            }
          })
          .catch(() => {});
      }
    };
    document.addEventListener("visibilitychange", onVisibilityChange);

    return () => {
      document.removeEventListener("visibilitychange", onVisibilityChange);
      unlistenStatus?.();
      unlistenUpdate?.();
      unlistenNav?.();
      unlistenShared?.();
    };
  }, [loadConfig, loadStatus, loadUpdateState]);

  const a11yMissing =
    status?.platform_status.platform === "android" &&
    status.platform_status.permissions.some(
      (p) => p.name === "Accessibility Service" && p.state === "missing"
    );

  const handleCycleTheme = async () => {
    const idx = THEME_CYCLE.indexOf(theme);
    const next = THEME_CYCLE[(idx + 1) % THEME_CYCLE.length];
    try {
      const saved = await setTheme(next);
      latestThemeRef.current = saved;
      setConfig((prev) => (prev ? { ...prev, theme: saved } : prev));
    } catch (err) {
      toast.push(String(err), "error");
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
    const saved = await api.updateConfig({
      ...config,
      theme: latestThemeRef.current,
      privacy: nextPrivacy,
    });
    setConfig(saved);
    latestThemeRef.current = saved.theme;
    await loadStatus();
    toast.push("Privacy rules saved.");
  };

  const saveStorage = async (fields: StorageFields) => {
    if (!config) return;
    const saved = await api.updateConfig({
      ...config,
      ...fields,
      theme: latestThemeRef.current,
    });
    setConfig(saved);
    latestThemeRef.current = saved.theme;
    await loadStatus();
    toast.push("Settings saved.");
  };

  const toggleFloatingPill = async (enabled: boolean) => {
    if (!config) return;
    try {
      const saved = await api.updateConfig({
        ...config,
        theme: latestThemeRef.current,
        android_floating_pill_enabled: enabled,
      });
      setConfig(saved);
      latestThemeRef.current = saved.theme;
      await loadStatus();
      toast.push(enabled ? "Floating pill enabled." : "Floating pill disabled.");
    } catch (err) {
      toast.push(`Could not update floating pill setting: ${String(err)}`, "error");
    }
  };

  const handleOpenSettings = async (fn: () => Promise<void>) => {
    try {
      await fn();
    } catch (err) {
      toast.push(String(err), "error");
    }
  };

  const handleCopyShared = async () => {
    if (!sharedText) return;
    try {
      await navigator.clipboard.writeText(sharedText);
      toast.push("Copied selected text.");
    } catch {
      toast.push("Could not copy text in WebView.", "error");
    }
  };

  const ThemeIcon = themeIcon(theme);
  const isMobile = capabilities?.is_mobile ?? true;

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-background text-foreground">
      {/* Safe-area-aware mobile header */}
      <header
        className="flex shrink-0 items-center justify-between gap-2 border-b border-border bg-sidebar px-3.5 pb-2"
        style={{ paddingTop: "max(0.5rem, env(safe-area-inset-top))" }}
      >
        <div className="flex min-w-0 items-center gap-2">
          <span className="truncate text-sm font-semibold tracking-tight">
            Draftkeep
          </span>
          <Badge variant={status?.paused ? "warning" : "success"}>
            <span
              className={cn(
                "size-1.5 rounded-full",
                status?.paused ? "bg-warning" : "bg-success"
              )}
            />
            {status ? (status.paused ? "Paused" : "Active") : "..."}
          </Badge>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <Button
            variant="outline"
            size="icon"
            aria-label={status?.paused ? "Resume capture" : "Pause capture"}
            onClick={() => void handleTogglePause()}
          >
            {status?.paused ? <Play className="size-4" /> : <Pause className="size-4" />}
          </Button>
          <Button
            variant="ghost"
            size="icon"
            aria-label={`Theme: ${theme}`}
            onClick={() => void handleCycleTheme()}
          >
            <ThemeIcon className="size-4" />
          </Button>
        </div>
      </header>

      <main
        ref={mainRef}
        className={cn(
          "min-h-0 flex-1",
          activeTab === "history"
            ? "flex flex-col overflow-hidden"
            : "overflow-y-auto px-3.5 py-3"
        )}
      >
        {/* Android Accessibility onboarding banner & selected text banner */}
        {(a11yMissing || sharedText) && (
          <div
            className={cn(
              "shrink-0 space-y-2.5",
              activeTab === "history" ? "max-h-[42vh] overflow-y-auto px-3 pt-2.5 pb-1" : "mb-3"
            )}
          >
            {a11yMissing && (
              <Alert variant="warning">
                <AlertTriangle />
                <div className="min-w-0 flex-1 space-y-2">
                  <AlertTitle>Enable Accessibility Service to start saving drafts</AlertTitle>
                  <AlertDescription className="space-y-1 text-xs">
                    <p>
                      On Android 13+ sideloaded APKs, open <strong>App Info</strong> → menu (⋮) →{" "}
                      <strong>Allow restricted settings</strong>, then enable <strong>Draftkeep</strong> in Accessibility Settings.
                    </p>
                  </AlertDescription>
                  <div className="flex flex-wrap gap-2 pt-1">
                    <Button
                      size="sm"
                      onClick={() => void handleOpenSettings(api.openAccessibilitySettings)}
                    >
                      <Settings />
                      Open Accessibility
                    </Button>
                    <Button
                      size="sm"
                      variant="outline"
                      onClick={() => void handleOpenSettings(api.openAppDetailsSettings)}
                    >
                      App Info
                    </Button>
                    <Button
                      size="sm"
                      variant="outline"
                      onClick={() => void handleOpenSettings(api.openBatterySettings)}
                    >
                      <BatteryCharging />
                      Battery
                    </Button>
                  </div>
                </div>
              </Alert>
            )}

            {/* Selected text forwarded via ACTION_PROCESS_TEXT */}
            {sharedText && (
              <Card className="space-y-2 p-3 shadow-none">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs font-semibold">Selected Text</span>
                  <Button
                    variant="ghost"
                    size="icon"
                    aria-label="Dismiss selected text"
                    onClick={() => setSharedText(null)}
                  >
                    <X className="size-3.5" />
                  </Button>
                </div>
                <p
                  dir="auto"
                  className="line-clamp-4 whitespace-pre-wrap break-words rounded-md bg-muted/50 p-2 text-xs"
                >
                  {sharedText}
                </p>
                <div className="flex flex-wrap gap-2">
                  <Button
                    size="sm"
                    onClick={() => {
                      setHistorySeedQuery(sharedText.trim().slice(0, 80));
                      setActiveTab("history");
                    }}
                  >
                    <Search />
                    Search History
                  </Button>
                  <Button size="sm" variant="outline" onClick={() => void handleCopyShared()}>
                    <Copy />
                    Copy
                  </Button>
                </div>
              </Card>
            )}
          </div>
        )}

        {activeTab === "history" && (
          <MobileHistoryView
            refreshSignal={refreshSignal}
            initialQuery={historySeedQuery}
            onDataChanged={() => void loadStatus()}
          />
        )}
        {activeTab === "privacy" && (
          <PrivacyTab config={config} onSave={savePrivacy} />
        )}
        {activeTab === "storage" && (
          <div className="space-y-4">
            <StorageTab
              config={config}
              capabilities={capabilities}
              onSave={saveStorage}
              onToggleFloatingPill={toggleFloatingPill}
            />
            <Card className="space-y-2 p-3.5 shadow-none">
              <div className="text-xs font-semibold">Panic Wipe</div>
              <div className="flex flex-wrap gap-2">
                <Button variant="warn-soft" onClick={() => void handleWipeRecent()}>
                  <Flame />
                  Wipe Last 5 Min
                </Button>
                <AlertDialog>
                  <AlertDialogTrigger asChild>
                    <Button variant="destructive-soft">
                      <Trash2 />
                      Wipe All History
                    </Button>
                  </AlertDialogTrigger>
                  <AlertDialogContent>
                    <AlertDialogHeader>
                      <AlertDialogTitle>Wipe all typing history?</AlertDialogTitle>
                      <AlertDialogDescription>
                        Permanently deletes every draft and snapshot from the encrypted database, clears memory buffers, rebuilds the search index, and truncates the WAL.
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
            </Card>
          </div>
        )}
        {activeTab === "diagnostics" && (
          <DiagnosticsTab
            status={status}
            onRefresh={() => void loadStatus()}
            onOpenAccessibilitySettings={() =>
              void handleOpenSettings(api.openAccessibilitySettings)
            }
            onOpenAppDetailsSettings={() =>
              void handleOpenSettings(api.openAppDetailsSettings)
            }
            onOpenBatterySettings={() =>
              void handleOpenSettings(api.openBatterySettings)
            }
          />
        )}
        {activeTab === "updates" && (
          <UpdatesTab
            state={updateState}
            isMobile={isMobile}
            autoCheckEnabled={config?.auto_check_updates ?? false}
            onCheck={async () => {
              const next = await api.checkForUpdate();
              setUpdateState(next);
            }}
            onInstall={async () => {
              const next = await api.installUpdate();
              setUpdateState(next);
            }}
            onOpenReleasePage={async (url) => {
              try {
                await api.openReleasePage(url);
              } catch (err) {
                toast.push(String(err), "error");
              }
            }}
            onToggleAutoCheck={async () => {}}
          />
        )}
      </main>

      {/* Bottom mobile navigation respecting gesture bar inset */}
      <nav
        aria-label="Primary navigation"
        className="grid shrink-0 grid-cols-5 border-t border-border bg-sidebar px-1 pt-0.5"
        style={{ paddingBottom: "max(0.4rem, env(safe-area-inset-bottom))" }}
      >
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
                "flex min-h-[44px] flex-col items-center justify-center gap-0.5 rounded-md px-1 py-1 text-[10px] font-medium transition-colors",
                active
                  ? "bg-accent text-foreground"
                  : "text-muted-foreground"
              )}
            >
              <Icon className="size-4 shrink-0" />
              <span>{label}</span>
            </button>
          );
        })}
      </nav>
    </div>
  );
}

export function MobileApp() {
  return (
    <ToastProvider mobileOffset>
      <MobileShell />
    </ToastProvider>
  );
}
