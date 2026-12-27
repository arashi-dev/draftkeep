import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Check,
  Copy,
  Filter,
  Pin,
  PinOff,
  Radio,
  RefreshCw,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { api, type EntryDetail, type EntrySummary } from "@/lib/tauri";
import {
  boundaryLabel,
  cn,
  formatFullTime,
  formatRelativeTime,
} from "@/lib/utils";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useToast } from "@/components/ui/toast";

type StatusFilter = "all" | "pinned" | "live";

interface AppOption {
  appId: string;
  label: string;
  count: number;
}

interface EntryGroup {
  key: string;
  label: string;
  items: EntrySummary[];
}

interface MobileHistoryViewProps {
  refreshSignal: number;
  initialQuery?: string;
  onDataChanged: () => void;
}

function displayAppName(item: { app_id: string; window_title: string }): string {
  const title = item.window_title.trim();
  if (title && title !== item.app_id) return title;
  return item.app_id || "App";
}

function sectionLabelForEntry(item: EntrySummary): { key: string; label: string } {
  if (item.is_pinned) {
    return { key: "pinned", label: "Pinned" };
  }
  const now = new Date();
  const date = new Date(item.updated_at_ms);
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const startOfDate = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const dayDiff = Math.round((startOfToday - startOfDate) / 86_400_000);

  if (dayDiff <= 0) return { key: "today", label: "Today" };
  if (dayDiff === 1) return { key: "yesterday", label: "Yesterday" };
  const sameYear = date.getFullYear() === now.getFullYear();
  const label = date.toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    ...(sameYear ? {} : { year: "numeric" }),
  });
  return { key: `d-${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`, label };
}

function formatCompactTime(ms: number): string {
  const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (diffSec < 60) return "now";
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m`;
  if (diffSec < 86_400) return `${Math.floor(diffSec / 3600)}h`;
  return new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

export function MobileHistoryView({
  refreshSignal,
  initialQuery,
  onDataChanged,
}: MobileHistoryViewProps) {
  const toast = useToast();
  const [query, setQuery] = useState(initialQuery ?? "");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [appFilter, setAppFilter] = useState<string | null>(null);
  const [rawRows, setRawRows] = useState<EntrySummary[]>([]);
  const [knownApps, setKnownApps] = useState<AppOption[]>([]);
  const [loading, setLoading] = useState(false);
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [detail, setDetail] = useState<EntryDetail | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);

  const searchSeqRef = useRef(0);
  const detailSeqRef = useRef(0);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    if (initialQuery !== undefined) {
      setQuery(initialQuery);
      setStatusFilter("all");
      setAppFilter(null);
    }
  }, [initialQuery]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  const loadRows = useCallback(async () => {
    const seq = ++searchSeqRef.current;
    setLoading(true);
    try {
      const next = await api.searchEntries(
        query,
        {
          app_id: appFilter,
          pinned_only: statusFilter === "pinned",
          since_ms: null,
          until_ms: null,
        },
        250,
        0
      );
      if (seq !== searchSeqRef.current) return;
      setRawRows(next);
      setSelectedId((prev) =>
        prev !== null && next.some((item) => item.id === prev) ? prev : null
      );

      // Update app chips from unfiltered results so selecting one app does not hide the others.
      if (!query.trim() && appFilter === null && statusFilter === "all") {
        const map = new Map<string, AppOption>();
        for (const row of next) {
          const id = row.app_id || "";
          if (!id) continue;
          const existing = map.get(id);
          if (existing) {
            existing.count += 1;
          } else {
            map.set(id, { appId: id, label: displayAppName(row), count: 1 });
          }
        }
        setKnownApps(
          Array.from(map.values()).sort((a, b) => b.count - a.count || a.label.localeCompare(b.label))
        );
      }
    } catch (err) {
      if (seq === searchSeqRef.current) {
        toast.push(String(err), "error");
      }
    } finally {
      if (seq === searchSeqRef.current) {
        setLoading(false);
      }
    }
  }, [appFilter, query, statusFilter, toast]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void loadRows();
    }, 60);
    return () => window.clearTimeout(timer);
  }, [loadRows, refreshSignal]);

  useEffect(() => {
    const seq = ++detailSeqRef.current;
    if (selectedId === null) {
      setDetail(null);
      setDetailLoading(false);
      return;
    }
    setDetailLoading(true);
    api
      .getEntry(selectedId)
      .then((res) => {
        if (seq === detailSeqRef.current) {
          setDetail(res);
          setDetailLoading(false);
        }
      })
      .catch((err) => {
        if (seq === detailSeqRef.current) {
          setDetailLoading(false);
          toast.push(String(err), "error");
        }
      });
  }, [selectedId, refreshSignal, toast]);

  // Escape closes detail sheet.
  useEffect(() => {
    if (selectedId === null) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setSelectedId(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [selectedId]);

  const rows = useMemo(() => {
    if (statusFilter === "live") {
      return rawRows.filter((item) => item.is_live);
    }
    return rawRows;
  }, [rawRows, statusFilter]);

  const groups = useMemo<EntryGroup[]>(() => {
    const out: EntryGroup[] = [];
    for (const item of rows) {
      const { key, label } = sectionLabelForEntry(item);
      const last = out[out.length - 1];
      if (last && last.key === key) {
        last.items.push(item);
      } else {
        out.push({ key, label, items: [item] });
      }
    }
    return out;
  }, [rows]);

  const hasActiveFilters =
    query.trim().length > 0 || statusFilter !== "all" || appFilter !== null;

  const hasLiveDrafts = useMemo(
    () => rawRows.some((item) => item.is_live),
    [rawRows]
  );

  const handleResetFilters = () => {
    setQuery("");
    setStatusFilter("all");
    setAppFilter(null);
  };

  const handleCopyById = async (id: number, e?: React.MouseEvent) => {
    e?.stopPropagation();
    try {
      await api.copyEntry(id);
      setCopiedId(id);
      toast.push("Copied to clipboard.");
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        setCopiedId((cur) => (cur === id ? null : cur));
      }, 1500);
    } catch (err) {
      toast.push(String(err), "error");
    }
  };

  const handlePinDetail = async () => {
    if (!detail) return;
    try {
      await api.setEntryPinned(detail.id, !detail.is_pinned);
      const refreshed = await api.getEntry(detail.id);
      setDetail(refreshed);
      await loadRows();
      onDataChanged();
      toast.push(refreshed?.is_pinned ? "Pinned entry." : "Unpinned entry.");
    } catch (err) {
      toast.push(String(err), "error");
    }
  };

  const handleDeleteDetail = async () => {
    if (!detail) return;
    const deletedId = detail.id;
    try {
      await api.deleteEntry(deletedId);
      setSelectedId(null);
      setDetail(null);
      await loadRows();
      onDataChanged();
      toast.push("Entry deleted.");
    } catch (err) {
      toast.push(String(err), "error");
    }
  };

  const selectedSummary =
    selectedId !== null ? rows.find((item) => item.id === selectedId) ?? null : null;

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      {/* Compact sticky search + filter strip */}
      <div className="shrink-0 space-y-2 border-b border-border bg-background px-3 pb-2 pt-2">
        <div className="flex items-center gap-1.5">
          <div className="relative min-w-0 flex-1">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground" />
            <input
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search drafts..."
              autoComplete="off"
              spellCheck={false}
              className="h-9 w-full rounded-lg border border-input bg-secondary/45 pl-8 pr-8 text-[13px] text-foreground placeholder:text-muted-foreground focus:border-ring focus:bg-background focus:outline-none focus:ring-2 focus:ring-ring/30"
            />
            {query.length > 0 && (
              <button
                type="button"
                aria-label="Clear search"
                onClick={() => setQuery("")}
                className="absolute right-1.5 top-1/2 flex size-6 -translate-y-1/2 items-center justify-center rounded-full text-muted-foreground active:bg-accent"
              >
                <X className="size-3.5" />
              </button>
            )}
          </div>
          <Button
            variant="outline"
            size="icon"
            aria-label="Refresh history"
            className="h-9 w-9 shrink-0 rounded-lg"
            onClick={() => void loadRows()}
          >
            <RefreshCw className={cn("size-3.5", loading && "animate-spin")} />
          </Button>
        </div>

        {/* Single-line horizontal chip strip */}
        <div
          role="group"
          aria-label="Filter history"
          className="no-scrollbar flex items-center gap-1.5 overflow-x-auto pb-0.5"
        >
          <button
            type="button"
            aria-pressed={statusFilter === "all" && appFilter === null}
            onClick={() => {
              setStatusFilter("all");
              setAppFilter(null);
            }}
            className={cn(
              "inline-flex h-7 shrink-0 touch-manipulation items-center gap-1 rounded-full border px-2.5 text-[11px] font-medium transition-colors",
              statusFilter === "all" && appFilter === null
                ? "border-primary bg-primary text-primary-foreground"
                : "border-border bg-card text-muted-foreground active:bg-accent"
            )}
          >
            <span>All</span>
            {statusFilter === "all" && appFilter === null && !query.trim() && (
              <span className="font-mono text-[10px] opacity-75">{rows.length}</span>
            )}
          </button>

          <button
            type="button"
            aria-pressed={statusFilter === "pinned"}
            onClick={() =>
              setStatusFilter((prev) => (prev === "pinned" ? "all" : "pinned"))
            }
            className={cn(
              "inline-flex h-7 shrink-0 touch-manipulation items-center gap-1 rounded-full border px-2.5 text-[11px] font-medium transition-colors",
              statusFilter === "pinned"
                ? "border-primary bg-primary text-primary-foreground"
                : "border-border bg-card text-muted-foreground active:bg-accent"
            )}
          >
            <Pin className="size-3" />
            <span>Pinned</span>
          </button>

          <button
            type="button"
            aria-pressed={statusFilter === "live"}
            onClick={() =>
              setStatusFilter((prev) => (prev === "live" ? "all" : "live"))
            }
            className={cn(
              "inline-flex h-7 shrink-0 touch-manipulation items-center gap-1 rounded-full border px-2.5 text-[11px] font-medium transition-colors",
              statusFilter === "live"
                ? "border-primary bg-primary text-primary-foreground"
                : "border-border bg-card text-muted-foreground active:bg-accent"
            )}
          >
            <span
              className={cn(
                "size-1.5 rounded-full",
                statusFilter === "live"
                  ? "bg-primary-foreground"
                  : hasLiveDrafts
                    ? "bg-success"
                    : "bg-muted-foreground/40"
              )}
            />
            <span>Live</span>
          </button>

          {knownApps.length > 0 && (
            <span className="mx-0.5 h-4 w-px shrink-0 bg-border" aria-hidden="true" />
          )}

          {knownApps.map((app) => {
            const active = appFilter === app.appId;
            return (
              <button
                key={app.appId}
                type="button"
                aria-pressed={active}
                onClick={() =>
                  setAppFilter((prev) => (prev === app.appId ? null : app.appId))
                }
                className={cn(
                  "inline-flex h-7 max-w-[140px] shrink-0 touch-manipulation items-center gap-1 rounded-full border px-2.5 text-[11px] font-medium transition-colors",
                  active
                    ? "border-primary bg-primary text-primary-foreground"
                    : "border-border bg-card text-muted-foreground active:bg-accent"
                )}
              >
                <span className="truncate">{app.label}</span>
              </button>
            );
          })}
        </div>
      </div>

      {/* Full-height scannable entry list */}
      <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain">
        {rows.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-2 px-6 py-16 text-center">
            <div className="flex size-10 items-center justify-center rounded-full bg-muted text-muted-foreground">
              <Search className="size-4" />
            </div>
            <p className="text-sm font-medium text-foreground">
              {hasActiveFilters
                ? "No matching entries"
                : loading
                  ? "Loading history..."
                  : "No drafts saved yet"}
            </p>
            <p className="max-w-[240px] text-xs text-muted-foreground">
              {hasActiveFilters
                ? "Try clearing your search or filter chips."
                : "Start typing in any app while Draftkeep is active to see recovered drafts here."}
            </p>
            {hasActiveFilters && (
              <Button
                variant="outline"
                size="sm"
                className="mt-1"
                onClick={handleResetFilters}
              >
                Reset filters
              </Button>
            )}
          </div>
        ) : (
          <div className="pb-3">
            {groups.map((group) => (
              <section key={group.key}>
                <div className="sticky top-0 z-10 flex items-center justify-between border-b border-border/60 bg-background/95 px-3.5 py-1 backdrop-blur-sm">
                  <span className="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">
                    {group.label}
                  </span>
                  <span className="font-mono text-[10px] text-muted-foreground/80">
                    {group.items.length}
                  </span>
                </div>
                <div className="divide-y divide-border/70">
                  {group.items.map((item) => {
                    const isCopied = copiedId === item.id;
                    return (
                      <div
                        key={item.id}
                        role="button"
                        tabIndex={0}
                        onClick={() => setSelectedId(item.id)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" || e.key === " ") {
                            e.preventDefault();
                            setSelectedId(item.id);
                          }
                        }}
                        className="flex touch-manipulation items-center gap-2 py-2.5 pl-3.5 pr-1.5 transition-colors active:bg-accent/70 cursor-pointer"
                        style={{ WebkitTapHighlightColor: "transparent" }}
                      >
                        <div className="min-w-0 flex-1 space-y-0.5">
                          <div className="flex items-center justify-between gap-2">
                            <div className="flex min-w-0 items-center gap-1.5">
                              <span className="truncate text-[11px] font-semibold text-muted-foreground">
                                {displayAppName(item)}
                              </span>
                              {item.is_pinned && (
                                <Pin
                                  aria-label="Pinned"
                                  className="size-2.5 shrink-0 text-foreground/70"
                                />
                              )}
                              {item.is_live && (
                                <Radio
                                  aria-label="Live draft"
                                  className="size-2.5 shrink-0 text-success"
                                />
                              )}
                            </div>
                            <span className="shrink-0 font-mono text-[10px] text-muted-foreground/90">
                              {formatCompactTime(item.updated_at_ms)}
                            </span>
                          </div>
                          <p
                            dir="auto"
                            className="line-clamp-2 break-words text-[13px] leading-[1.35] text-foreground"
                          >
                            {item.preview}
                          </p>
                        </div>

                        <button
                          type="button"
                          aria-label={isCopied ? "Copied" : "Copy entry"}
                          onClick={(e) => void handleCopyById(item.id, e)}
                          className={cn(
                            "flex size-9 shrink-0 touch-manipulation items-center justify-center rounded-lg transition-colors active:bg-accent",
                            isCopied
                              ? "text-success"
                              : "text-muted-foreground hover:text-foreground"
                          )}
                          style={{ WebkitTapHighlightColor: "transparent" }}
                        >
                          {isCopied ? (
                            <Check className="size-4" />
                          ) : (
                            <Copy className="size-4" />
                          )}
                        </button>
                      </div>
                    );
                  })}
                </div>
              </section>
            ))}
          </div>
        )}
      </div>

      {/* Bottom sheet reader & actions */}
      {selectedId !== null && (
        <div className="fixed inset-0 z-40 flex flex-col justify-end">
          <button
            type="button"
            aria-label="Close entry details"
            onClick={() => setSelectedId(null)}
            className="backdrop-enter absolute inset-0 bg-black/45"
          />
          <section
            role="dialog"
            aria-modal="true"
            aria-label="Entry details"
            className="sheet-enter relative flex max-h-[86dvh] w-full flex-col overflow-hidden rounded-t-2xl border-t border-border bg-background shadow-2xl"
          >
            {/* Grab bar */}
            <div className="flex shrink-0 justify-center pt-2">
              <span className="h-1 w-9 rounded-full bg-muted-foreground/30" />
            </div>

            {/* Sheet header */}
            <div className="flex shrink-0 items-start justify-between gap-2 border-b border-border px-4 pb-3 pt-2">
              <div className="min-w-0 flex-1 space-y-1">
                <div className="flex items-center gap-2">
                  <h2 className="truncate text-sm font-semibold text-foreground">
                    {detail
                      ? displayAppName(detail)
                      : selectedSummary
                        ? displayAppName(selectedSummary)
                        : "Draft"}
                  </h2>
                  {detail && (
                    <span className="shrink-0 font-mono text-[10px] text-muted-foreground">
                      {[...detail.content].length} chars
                    </span>
                  )}
                </div>
                {detail &&
                  detail.app_id &&
                  detail.app_id !== displayAppName(detail) && (
                    <p className="truncate font-mono text-[10px] text-muted-foreground">
                      {detail.app_id}
                    </p>
                  )}
                {detail && (
                  <div className="flex flex-wrap items-center gap-1 pt-0.5">
                    {detail.is_live && <Badge variant="success">Live</Badge>}
                    {detail.is_pinned && <Badge variant="default">Pinned</Badge>}
                    {!detail.is_live && detail.boundary_reason && (
                      <Badge variant="outline">
                        {boundaryLabel(detail.boundary_reason)}
                      </Badge>
                    )}
                    <Badge
                      variant={detail.verification === "verified" ? "success" : "outline"}
                    >
                      {detail.verification}
                    </Badge>
                    <span className="font-mono text-[10px] text-muted-foreground">
                      {formatRelativeTime(detail.updated_at_ms)}
                    </span>
                  </div>
                )}
              </div>

              <Button
                variant="ghost"
                size="icon"
                aria-label="Close"
                className="shrink-0 rounded-full"
                onClick={() => setSelectedId(null)}
              >
                <X className="size-4" />
              </Button>
            </div>

            {/* Sheet body */}
            <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-4 py-3">
              {detailLoading || !detail ? (
                <div className="py-10 text-center text-xs text-muted-foreground">
                  Loading entry...
                </div>
              ) : (
                <div className="space-y-3">
                  <pre
                    dir="auto"
                    className="whitespace-pre-wrap break-words font-sans text-sm leading-relaxed text-foreground select-text"
                  >
                    {detail.content}
                  </pre>
                  <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-2.5 text-[11px] text-muted-foreground">
                    <span className="font-mono">
                      {formatFullTime(detail.updated_at_ms)}
                    </span>
                    {detail.app_id && appFilter !== detail.app_id && (
                      <button
                        type="button"
                        onClick={() => {
                          setAppFilter(detail.app_id);
                          setStatusFilter("all");
                          setSelectedId(null);
                        }}
                        className="inline-flex items-center gap-1 rounded-full border border-border bg-card px-2 py-0.5 text-[11px] font-medium text-foreground active:bg-accent"
                      >
                        <Filter className="size-3" />
                        <span>Only {displayAppName(detail)}</span>
                      </button>
                    )}
                  </div>
                </div>
              )}
            </div>

            {/* Sticky action footer */}
            <div
              className="flex shrink-0 items-center gap-2 border-t border-border bg-sidebar/70 px-4 pt-2.5"
              style={{ paddingBottom: "max(0.75rem, env(safe-area-inset-bottom))" }}
            >
              <Button
                className="h-10 flex-1 text-xs font-semibold"
                disabled={!detail}
                onClick={() => detail && void handleCopyById(detail.id)}
              >
                {detail && copiedId === detail.id ? <Check /> : <Copy />}
                {detail && copiedId === detail.id ? "Copied" : "Copy"}
              </Button>
              <Button
                variant="outline"
                className="h-10 px-3.5 text-xs"
                disabled={!detail}
                onClick={() => void handlePinDetail()}
              >
                {detail?.is_pinned ? <PinOff /> : <Pin />}
                {detail?.is_pinned ? "Unpin" : "Pin"}
              </Button>
              <Button
                variant="destructive-soft"
                className="h-10 px-3.5 text-xs"
                disabled={!detail}
                onClick={() => void handleDeleteDetail()}
              >
                <Trash2 />
                Delete
              </Button>
            </div>
          </section>
        </div>
      )}
    </div>
  );
}
