import {
  AlertTriangle,
  Info,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
} from "lucide-react";
import type { AppStatus, PermissionState } from "@/lib/tauri";
import { formatBytes } from "@/lib/utils";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";

interface DiagnosticsTabProps {
  status: AppStatus | null;
  onRefresh: () => void;
  onOpenAccessibilitySettings?: () => void;
  onOpenAppDetailsSettings?: () => void;
  onOpenBatterySettings?: () => void;
}

function permBadgeVariant(state: PermissionState) {
  switch (state) {
    case "granted":
    case "not_required":
      return "success" as const;
    case "missing":
      return "warning" as const;
    default:
      return "outline" as const;
  }
}

export function DiagnosticsTab({
  status,
  onRefresh,
  onOpenAccessibilitySettings,
  onOpenAppDetailsSettings,
  onOpenBatterySettings,
}: DiagnosticsTabProps) {
  if (!status) {
    return (
      <div className="p-6 text-xs text-muted-foreground">
        Loading diagnostics...
      </div>
    );
  }

  const kpis = [
    {
      label: "Platform",
      value: `${status.platform_status.platform} (${status.platform_status.session})`,
    },
    { label: "Capture Mode", value: status.platform_status.mode },
    {
      label: "Total Entries",
      value: status.stats ? String(status.stats.total_entries) : "—",
    },
    {
      label: "Live Drafts",
      value: status.stats ? String(status.stats.live_entries) : "—",
    },
    {
      label: "Pinned Entries",
      value: status.stats ? String(status.stats.pinned_entries) : "—",
    },
    {
      label: "Encrypted DB Size",
      value: status.stats ? formatBytes(status.stats.db_size_bytes) : "—",
    },
    {
      label: "Cipher Engine",
      value: status.stats?.cipher_version || "Unavailable",
    },
    {
      label: "Recovered on Startup",
      value: String(status.startup_recovered ?? 0),
    },
  ];

  const notices = status.platform_status.notices || [];

  return (
    <div className="flex max-w-4xl flex-col gap-5 pb-6">
      <header className="flex items-start justify-between gap-3">
        <div className="space-y-1">
          <h1 className="text-lg font-semibold tracking-tight">
            Diagnostics &amp; Permissions
          </h1>
          <p className="text-xs text-muted-foreground">
            Monitor capture backend mode, encrypted storage health, and OS permissions.
          </p>
        </div>
        <Button variant="outline" onClick={onRefresh}>
          <RefreshCw />
          Refresh
        </Button>
      </header>

      <div className="flex flex-col gap-2">
        {status.storage_error && (
          <Alert variant="danger">
            <ShieldAlert />
            <div>
              <AlertTitle>Encrypted storage unavailable</AlertTitle>
              <AlertDescription>
                Capture is paused because Draftkeep refuses plaintext fallback: {status.storage_error}
              </AlertDescription>
            </div>
          </Alert>
        )}

        {status.platform_status.mode === "accessibility_only" && (
          <Alert variant="warning">
            <Info />
            <div>
              <AlertTitle>Accessibility-only capture mode</AlertTitle>
              <AlertDescription>
                {status.platform_status.platform === "android"
                  ? "Capturing editable non-password text via Draftkeep's Android Accessibility Service. Android 14+ views marked accessibilityDataSensitive are hidden by the OS, and some mobile browsers do not expose incognito state in window titles."
                  : "Running without global hook fallback. On Linux Wayland v1 this requires zero elevated permissions."}
              </AlertDescription>
            </div>
          </Alert>
        )}

        {status.platform_status.platform === "android" && (
          <div className="flex flex-wrap gap-2 pt-0.5">
            {onOpenAccessibilitySettings && (
              <Button size="sm" variant="outline" onClick={onOpenAccessibilitySettings}>
                Accessibility Settings
              </Button>
            )}
            {onOpenAppDetailsSettings && (
              <Button size="sm" variant="outline" onClick={onOpenAppDetailsSettings}>
                App Info / Restricted Settings
              </Button>
            )}
            {onOpenBatterySettings && (
              <Button size="sm" variant="outline" onClick={onOpenBatterySettings}>
                Battery Optimization
              </Button>
            )}
          </div>
        )}

        {status.config_notice && (
          <Alert variant="warning">
            <AlertTriangle />
            <div>
              <AlertTitle>Configuration notice</AlertTitle>
              <AlertDescription>{status.config_notice}</AlertDescription>
            </div>
          </Alert>
        )}
      </div>

      <section className="grid grid-cols-2 gap-2.5 lg:grid-cols-4">
        {kpis.map((item) => (
          <Card key={item.label} className="p-3.5 shadow-none">
            <div className="text-[11px] text-muted-foreground">{item.label}</div>
            <div className="mt-1 break-words font-mono text-xs font-semibold leading-snug sm:text-sm">
              {item.value}
            </div>
          </Card>
        ))}
      </section>

      <section className="space-y-2.5">
        <h2 className="text-xs font-semibold text-foreground">
          Platform Permissions
        </h2>
        <div className="flex flex-col gap-2">
          {status.platform_status.permissions.length === 0 ? (
            <Card className="p-3.5 text-xs text-muted-foreground shadow-none">
              No platform permission entries reported.
            </Card>
          ) : (
            status.platform_status.permissions.map((perm) => (
              <Card
                key={perm.name}
                className="flex items-start gap-3 p-3.5 shadow-none"
              >
                {perm.state === "missing" ? (
                  <AlertTriangle className="mt-0.5 size-4 shrink-0 text-warning" />
                ) : (
                  <ShieldCheck className="mt-0.5 size-4 shrink-0 text-success" />
                )}
                <div className="min-w-0 flex-1 space-y-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-xs font-semibold">{perm.name}</span>
                    <Badge variant={permBadgeVariant(perm.state)}>
                      {perm.state.replace("_", " ")}
                    </Badge>
                  </div>
                  <p className="text-[11px] leading-relaxed text-muted-foreground">
                    {perm.guidance}
                  </p>
                </div>
              </Card>
            ))
          )}
        </div>
      </section>

      <section className="space-y-2.5">
        <h2 className="text-xs font-semibold text-foreground">Notices</h2>
        <Card className="p-3.5 shadow-none">
          {notices.length === 0 ? (
            <p className="text-xs text-muted-foreground">
              No warnings or degraded-mode notices.
            </p>
          ) : (
            <ul className="list-disc space-y-1.5 pl-4 text-xs text-muted-foreground">
              {notices.map((note, idx) => (
                <li key={`${idx}-${note.slice(0, 12)}`}>{note}</li>
              ))}
            </ul>
          )}
        </Card>
      </section>
    </div>
  );
}
