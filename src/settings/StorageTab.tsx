import { useEffect, useRef, useState } from "react";
import { Save } from "lucide-react";
import type { AppConfig, PlatformCapabilities } from "@/lib/tauri";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { RuleListEditor } from "./RuleListEditor";

export type StorageFields = Pick<
  AppConfig,
  | "idle_timeout_secs"
  | "shrink_min_chars"
  | "shrink_ratio_percent"
  | "retention_days"
  | "max_db_size_mb"
  | "summon_hotkey"
  | "pause_hotkey"
  | "autostart"
  | "android_floating_pill_enabled"
  | "android_pill_excluded_apps"
>;

interface StorageTabProps {
  config: AppConfig | null;
  capabilities?: PlatformCapabilities | null;
  onSave: (fields: StorageFields) => Promise<void>;
  onToggleFloatingPill?: (enabled: boolean) => Promise<void>;
}

export function StorageTab({
  config,
  capabilities,
  onSave,
  onToggleFloatingPill,
}: StorageTabProps) {
  const [fields, setFields] = useState<StorageFields | null>(() =>
    config
      ? {
          idle_timeout_secs: config.idle_timeout_secs,
          shrink_min_chars: config.shrink_min_chars,
          shrink_ratio_percent: config.shrink_ratio_percent,
          retention_days: config.retention_days,
          max_db_size_mb: config.max_db_size_mb,
          summon_hotkey: config.summon_hotkey,
          pause_hotkey: config.pause_hotkey,
          autostart: config.autostart,
          android_floating_pill_enabled: config.android_floating_pill_enabled,
          android_pill_excluded_apps: config.android_pill_excluded_apps,
        }
      : null
  );
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const prevConfigAutostartRef = useRef<boolean | undefined>(config?.autostart);

  useEffect(() => {
    if (config && !fields) {
      prevConfigAutostartRef.current = config.autostart;
      setFields({
        idle_timeout_secs: config.idle_timeout_secs,
        shrink_min_chars: config.shrink_min_chars,
        shrink_ratio_percent: config.shrink_ratio_percent,
        retention_days: config.retention_days,
        max_db_size_mb: config.max_db_size_mb,
        summon_hotkey: config.summon_hotkey,
        pause_hotkey: config.pause_hotkey,
        autostart: config.autostart,
        android_floating_pill_enabled: config.android_floating_pill_enabled,
        android_pill_excluded_apps: config.android_pill_excluded_apps,
      });
    }
  }, [config, fields]);

  // Keep the autostart toggle synced when live OS state (e.g. Task Manager) refreshes.
  useEffect(() => {
    if (!config) return;
    if (prevConfigAutostartRef.current !== config.autostart) {
      prevConfigAutostartRef.current = config.autostart;
      setFields((prev) =>
        prev ? { ...prev, autostart: config.autostart } : prev
      );
    }
  }, [config]);

  const isMobile = capabilities?.is_mobile ?? false;
  const supportsHotkeys = capabilities?.supports_hotkeys ?? !isMobile;
  const supportsAutostart = capabilities?.supports_autostart ?? true;
  const showFloatingPill = capabilities?.supports_floating_pill ?? false;

  if (!fields) {
    return (
      <div className="p-6 text-xs text-muted-foreground">
        Loading settings...
      </div>
    );
  }

  const update = <K extends keyof StorageFields>(key: K, val: StorageFields[K]) => {
    setFields((prev) => (prev ? { ...prev, [key]: val } : prev));
  };

  const handleSave = async () => {
    setError(null);
    setSaving(true);
    try {
      await onSave({
        ...fields,
        summon_hotkey: fields.summon_hotkey.trim(),
        pause_hotkey: fields.pause_hotkey.trim(),
      });
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="flex max-w-2xl flex-col gap-5 pb-6">
      <header className="space-y-1">
        <h1 className="text-lg font-semibold tracking-tight">
          {isMobile ? "Storage, Startup & Floating Pill" : "Storage, Retention & Hotkeys"}
        </h1>
        <p className="text-xs text-muted-foreground">
          {isMobile
            ? "Tune snapshot boundaries, encrypted database limits, startup behavior, and the contextual floating quick-history pill."
            : "Tune snapshot boundaries, encrypted database limits, autostart behavior, and global keyboard shortcuts."}
        </p>
      </header>

      <Card className="shadow-none">
        <CardHeader>
          <CardTitle>Session &amp; Shrink Boundaries</CardTitle>
          <CardDescription>
            Control when active drafts freeze into immutable snapshots.
          </CardDescription>
        </CardHeader>
        <CardContent className="grid gap-4 sm:grid-cols-3">
          <div className="space-y-1.5">
            <Label htmlFor="cfg-idle">Idle timeout</Label>
            <div className="flex items-center gap-1.5">
              <Input
                id="cfg-idle"
                type="number"
                min={5}
                max={3600}
                value={fields.idle_timeout_secs}
                onChange={(e) => update("idle_timeout_secs", Number(e.target.value))}
                className="font-mono"
              />
              <span className="shrink-0 text-[11px] text-muted-foreground">sec</span>
            </div>
            <p className="text-[10px] text-muted-foreground">Range: 5–3600</p>
          </div>

          <div className="space-y-1.5">
            <Label htmlFor="cfg-shrink-min">Shrink min chars</Label>
            <div className="flex items-center gap-1.5">
              <Input
                id="cfg-shrink-min"
                type="number"
                min={3}
                max={5000}
                value={fields.shrink_min_chars}
                onChange={(e) => update("shrink_min_chars", Number(e.target.value))}
                className="font-mono"
              />
              <span className="shrink-0 text-[11px] text-muted-foreground">ch</span>
            </div>
            <p className="text-[10px] text-muted-foreground">Range: 3–5000</p>
          </div>

          <div className="space-y-1.5">
            <Label htmlFor="cfg-shrink-ratio">Shrink ratio</Label>
            <div className="flex items-center gap-1.5">
              <Input
                id="cfg-shrink-ratio"
                type="number"
                min={10}
                max={100}
                value={fields.shrink_ratio_percent}
                onChange={(e) => update("shrink_ratio_percent", Number(e.target.value))}
                className="font-mono"
              />
              <span className="shrink-0 text-[11px] text-muted-foreground">%</span>
            </div>
            <p className="text-[10px] text-muted-foreground">Range: 10–100</p>
          </div>
        </CardContent>
      </Card>

      <Card className="shadow-none">
        <CardHeader>
          <CardTitle>Encrypted Storage Limits</CardTitle>
          <CardDescription>
            Pinned entries and active live drafts are spared during automatic expiry sweeps.
          </CardDescription>
        </CardHeader>
        <CardContent className="grid gap-4 sm:grid-cols-2">
          <div className="space-y-1.5">
            <Label htmlFor="cfg-retention">Retention window</Label>
            <div className="flex items-center gap-1.5">
              <Input
                id="cfg-retention"
                type="number"
                min={1}
                max={3650}
                value={fields.retention_days}
                onChange={(e) => update("retention_days", Number(e.target.value))}
                className="font-mono"
              />
              <span className="shrink-0 text-[11px] text-muted-foreground">days</span>
            </div>
            <p className="text-[10px] text-muted-foreground">Range: 1–3650</p>
          </div>

          <div className="space-y-1.5">
            <Label htmlFor="cfg-max-mb">Max database cap</Label>
            <div className="flex items-center gap-1.5">
              <Input
                id="cfg-max-mb"
                type="number"
                min={10}
                max={50000}
                value={fields.max_db_size_mb}
                onChange={(e) => update("max_db_size_mb", Number(e.target.value))}
                className="font-mono"
              />
              <span className="shrink-0 text-[11px] text-muted-foreground">MB</span>
            </div>
            <p className="text-[10px] text-muted-foreground">Range: 10–50,000</p>
          </div>
        </CardContent>
      </Card>

      {(supportsHotkeys || supportsAutostart) && (
      <Card className="shadow-none">
        <CardHeader>
          <CardTitle>
            {supportsHotkeys ? "Startup & Global Hotkeys" : "Startup"}
          </CardTitle>
          <CardDescription>
            {supportsHotkeys ? (
              <>
                Use Tauri accelerator syntax such as <code className="font-mono">CmdOrCtrl+Shift+M</code>.
              </>
            ) : (
              "Control whether Draftkeep prepares capture automatically after your device unlocks."
            )}
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          {supportsHotkeys && (
            <div className="grid gap-4 sm:grid-cols-2">
              <div className="space-y-1.5">
                <Label htmlFor="cfg-summon-hotkey">Summon Quick Overlay</Label>
                <Input
                  id="cfg-summon-hotkey"
                  value={fields.summon_hotkey}
                  onChange={(e) => update("summon_hotkey", e.target.value)}
                  placeholder="CmdOrCtrl+Shift+M"
                  className="font-mono"
                />
              </div>

              <div className="space-y-1.5">
                <Label htmlFor="cfg-pause-hotkey">Pause / Resume capture</Label>
                <Input
                  id="cfg-pause-hotkey"
                  value={fields.pause_hotkey}
                  onChange={(e) => update("pause_hotkey", e.target.value)}
                  placeholder="CmdOrCtrl+Shift+P"
                  className="font-mono"
                />
              </div>
            </div>
          )}

          {supportsAutostart && (
            <div
              className={
                supportsHotkeys
                  ? "flex items-center justify-between gap-4 border-t border-border pt-4"
                  : "flex items-center justify-between gap-4"
              }
            >
              <div className="space-y-0.5">
                <Label htmlFor="cfg-autostart" className="cursor-pointer font-medium">
                  {isMobile ? "Start automatically after reboot" : "Launch automatically on login"}
                </Label>
                <p className="text-[11px] text-muted-foreground">
                  {isMobile
                    ? "Prepares Draftkeep in the background after device unlock. When off, capture stays paused after reboot until you open Draftkeep or resume from Quick Settings."
                    : "Starts Draftkeep quietly in your system tray when you sign in. You can also disable it in Task Manager or Login Items."}
                </p>
              </div>
              <Switch
                id="cfg-autostart"
                checked={fields.autostart}
                onCheckedChange={(v) => update("autostart", v)}
              />
            </div>
          )}
        </CardContent>
      </Card>
      )}

      {showFloatingPill && (
      <Card className="shadow-none">
        <CardHeader>
          <CardTitle>Floating Quick-History Pill</CardTitle>
          <CardDescription>
            Shows a draggable pill next to the edge when focusing an allowed non-password input. Uses Android Accessibility Overlay with no extra draw-over-apps permission.
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="flex items-center justify-between gap-4">
            <div className="space-y-0.5">
              <Label htmlFor="cfg-pill-enabled" className="cursor-pointer font-medium">
                Show floating pill on input focus
              </Label>
              <p className="text-[11px] text-muted-foreground">
                Tap to inspect drafts for the active app, insert empty fields, or copy safely.
              </p>
            </div>
            <Switch
              id="cfg-pill-enabled"
              checked={fields.android_floating_pill_enabled}
              onCheckedChange={(v) => {
                update("android_floating_pill_enabled", v);
                if (onToggleFloatingPill) {
                  void onToggleFloatingPill(v);
                }
              }}
            />
          </div>

          <div className="border-t border-border pt-4">
            <RuleListEditor
              id="android-pill-excluded-apps"
              title="Hide pill in these apps"
              description="Suppresses only the floating button for matching package names while background capture follows Privacy Gate rules."
              placeholder="e.g. com.example.game"
              rules={fields.android_pill_excluded_apps}
              onChange={(next) => update("android_pill_excluded_apps", next)}
            />
          </div>
        </CardContent>
      </Card>
      )}

      <div className="flex flex-wrap items-center gap-3 pt-1">
        <Button size="lg" disabled={saving} onClick={() => void handleSave()}>
          <Save />
          {saving ? "Saving..." : "Save Settings"}
        </Button>
        {error && (
          <span role="alert" className="text-xs font-medium text-destructive">
            {error}
          </span>
        )}
      </div>
    </div>
  );
}
