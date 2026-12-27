import {
  AlertTriangle,
  ArrowDownToLine,
  CheckCircle2,
  ExternalLink,
  Info,
  Loader2,
  RefreshCw,
} from "lucide-react";
import type { UpdateState } from "@/lib/tauri";
import { formatBytes, formatFullTime } from "@/lib/utils";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";

interface UpdatesTabProps {
  state: UpdateState | null;
  isMobile?: boolean;
  autoCheckEnabled: boolean;
  onCheck: () => Promise<void>;
  onInstall: () => Promise<void>;
  onOpenReleasePage: (url?: string | null) => Promise<void>;
  onToggleAutoCheck: (enabled: boolean) => Promise<void>;
}

export function UpdatesTab({
  state,
  isMobile = false,
  autoCheckEnabled,
  onCheck,
  onInstall,
  onOpenReleasePage,
  onToggleAutoCheck,
}: UpdatesTabProps) {
  if (!state) {
    return (
      <div className="p-6 text-xs text-muted-foreground">
        Loading update status...
      </div>
    );
  }

  const isChecking = state.phase === "checking";
  const isDownloading = state.phase === "downloading";
  const isInstalling = state.phase === "installing";
  const isBusy = isChecking || isDownloading || isInstalling;

  const progressPct =
    state.total_bytes && state.total_bytes > 0
      ? Math.min(100, Math.round((state.downloaded_bytes / state.total_bytes) * 100))
      : null;

  if (isMobile) {
    return (
      <div className="flex max-w-2xl flex-col gap-5 pb-6">
        <header className="space-y-1">
          <div className="flex items-center gap-2">
            <h1 className="text-lg font-semibold tracking-tight">Updates</h1>
            <Badge variant="outline" className="font-mono">
              v{state.current_version}
            </Badge>
          </div>
          <p className="text-xs text-muted-foreground">
            Android APKs are distributed through Draftkeep&apos;s official GitHub Releases page.
          </p>
        </header>

        <Card className="shadow-none">
          <CardHeader>
            <CardTitle>Manual APK updates</CardTitle>
            <CardDescription>
              Automatic in-app replacement is not used on Android. Open GitHub Releases to download newer signed APKs manually.
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            <Alert variant="neutral">
              <Info />
              <AlertDescription className="text-xs">
                Draftkeep keeps your drafts and configuration strictly on-device with zero sync or background network requests on Android.
              </AlertDescription>
            </Alert>
            <Button onClick={() => void onOpenReleasePage(state.release_url)}>
              <ExternalLink />
              Open GitHub Releases
            </Button>
          </CardContent>
        </Card>
      </div>
    );
  }

  return (
    <div className="flex max-w-2xl flex-col gap-5 pb-6">
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div className="space-y-1">
          <div className="flex items-center gap-2">
            <h1 className="text-lg font-semibold tracking-tight">Updates</h1>
            <Badge variant="outline" className="font-mono">
              v{state.current_version}
            </Badge>
          </div>
          <p className="text-xs text-muted-foreground">
            Check GitHub Releases for signed Draftkeep updates and install them automatically.
          </p>
        </div>

        <Button variant="outline" disabled={isBusy} onClick={() => void onCheck()}>
          {isChecking ? <Loader2 className="animate-spin" /> : <RefreshCw />}
          {isChecking ? "Checking..." : "Check for updates"}
        </Button>
      </header>

      <Card className="shadow-none">
        <CardHeader>
          <CardTitle className="flex items-center gap-2">
            {state.phase === "available" && state.available_version ? (
              <>
                <span>Update available</span>
                <Badge variant="success" className="font-mono">
                  v{state.available_version}
                </Badge>
              </>
            ) : state.phase === "downloading" ? (
              <span>Downloading v{state.available_version ?? ""}...</span>
            ) : state.phase === "installing" ? (
              <span>Installing v{state.available_version ?? ""}...</span>
            ) : state.phase === "checking" ? (
              <span>Checking for updates...</span>
            ) : state.phase === "up_to_date" ? (
              <span>Up to date</span>
            ) : state.phase === "error" ? (
              <span>Update check failed</span>
            ) : (
              <span>Version v{state.current_version}</span>
            )}
          </CardTitle>
          <CardDescription>
            {state.last_checked_ms
              ? `Last checked ${formatFullTime(state.last_checked_ms)}.`
              : "No update check has completed in this session yet."}
          </CardDescription>
        </CardHeader>

        <CardContent className="space-y-4">
          {state.phase === "idle" && (
            <div className="flex items-center gap-2.5 text-xs text-muted-foreground">
              <Info className="size-4 shrink-0" />
              <span>
                Click <strong>Check for updates</strong> to check for a newer release now.
              </span>
            </div>
          )}

          {state.phase === "checking" && (
            <div className="flex items-center gap-2.5 text-xs text-muted-foreground">
              <Loader2 className="size-4 shrink-0 animate-spin" />
              <span>Contacting GitHub Releases...</span>
            </div>
          )}

          {state.phase === "up_to_date" && (
            <div className="flex items-center gap-2.5 text-xs text-foreground">
              <CheckCircle2 className="size-4 shrink-0 text-success" />
              <span>
                Draftkeep <span className="font-mono">v{state.current_version}</span> is the latest available version.
              </span>
            </div>
          )}

          {state.phase === "error" && (
            <Alert variant="danger">
              <AlertTriangle />
              <div className="space-y-1">
                <AlertTitle>Could not check or install update</AlertTitle>
                <AlertDescription>{state.error || "Unknown updater error."}</AlertDescription>
              </div>
            </Alert>
          )}

          {(state.phase === "available" ||
            state.phase === "downloading" ||
            state.phase === "installing") && (
            <div className="space-y-4">
              {state.release_date && (
                <p className="text-[11px] text-muted-foreground">
                  Published: <span className="font-mono">{state.release_date}</span>
                </p>
              )}

              {state.release_notes && state.release_notes.trim().length > 0 && (
                <div className="rounded-md border border-border bg-muted/40 p-3">
                  <div className="mb-1.5 text-[11px] font-medium text-muted-foreground">
                    Release notes
                  </div>
                  <pre className="max-h-56 overflow-y-auto whitespace-pre-wrap break-words font-sans text-xs leading-relaxed text-foreground">
                    {state.release_notes.trim()}
                  </pre>
                </div>
              )}

              {isDownloading && (
                <div className="space-y-2">
                  <div className="flex items-center justify-between text-[11px] text-muted-foreground">
                    <span>
                      {formatBytes(state.downloaded_bytes)}
                      {state.total_bytes ? ` / ${formatBytes(state.total_bytes)}` : ""}
                    </span>
                    <span className="font-mono">
                      {progressPct !== null ? `${progressPct}%` : "Downloading..."}
                    </span>
                  </div>
                  <div className="h-2 w-full overflow-hidden rounded-full bg-muted">
                    <div
                      className="h-full bg-primary transition-[width] duration-150"
                      style={{
                        width: progressPct !== null ? `${progressPct}%` : "35%",
                      }}
                    />
                  </div>
                </div>
              )}

              {isInstalling && (
                <div className="flex items-center gap-2.5 text-xs text-foreground">
                  <Loader2 className="size-4 shrink-0 animate-spin" />
                  <span>
                    Applying update. Draftkeep will close and reopen automatically.
                  </span>
                </div>
              )}

              {state.phase === "available" && (
                <div className="space-y-2">
                  {!state.self_update_supported && (
                    <Alert variant="warning">
                      <Info />
                      <div>
                        <AlertTitle>Manual update required for this package type</AlertTitle>
                        <AlertDescription>
                          In-app self-update on Linux is supported for AppImage builds. Download the updated package for your distro from GitHub Releases.
                        </AlertDescription>
                      </div>
                    </Alert>
                  )}

                  <div className="flex flex-wrap items-center gap-2">
                    {state.self_update_supported ? (
                      <Button onClick={() => void onInstall()}>
                        <ArrowDownToLine />
                        Download &amp; Install
                      </Button>
                    ) : (
                      <Button onClick={() => void onOpenReleasePage(state.release_url)}>
                        <ExternalLink />
                        Open Release Page
                      </Button>
                    )}

                    <Button
                      variant="outline"
                      onClick={() => void onOpenReleasePage(state.release_url)}
                    >
                      <ExternalLink />
                      View on GitHub
                    </Button>
                  </div>

                  {state.self_update_supported && (
                    <p className="text-[11px] text-muted-foreground">
                      Draftkeep verifies the Ed25519 signature, stops capture cleanly, installs the update, and relaunches automatically.
                    </p>
                  )}
                </div>
              )}
            </div>
          )}

          {state.phase !== "available" &&
            state.phase !== "downloading" &&
            state.phase !== "installing" && (
              <div className="pt-1">
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => void onOpenReleasePage(null)}
                >
                  <ExternalLink />
                  Browse releases on GitHub
                </Button>
              </div>
            )}
        </CardContent>
      </Card>

      <Card className="shadow-none">
        <CardHeader>
          <CardTitle>Update Preferences</CardTitle>
          <CardDescription>
            Draftkeep never sends your drafts or settings over the network. Update checks only fetch release metadata from GitHub Releases.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <div className="flex items-center justify-between gap-4">
            <div className="space-y-0.5">
              <Label htmlFor="cfg-auto-updates" className="cursor-pointer font-medium">
                Automatically check for updates
              </Label>
              <p className="text-[11px] text-muted-foreground">
                Checks shortly after startup and every 12 hours, and sends a one-time notification when a new version is published.
              </p>
            </div>
            <Switch
              id="cfg-auto-updates"
              checked={autoCheckEnabled}
              onCheckedChange={(v) => void onToggleAutoCheck(v)}
            />
          </div>
        </CardContent>
      </Card>
    </div>
  );
}
