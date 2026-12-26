import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowDownToLine,
  Copy,
  GripVertical,
  Pin,
  PinOff,
  Radio,
  Search,
  Trash2,
} from "lucide-react";
import {
  api,
  type AppStatus,
  type EntryDetail,
  type EntrySummary,
  type UpdateState,
} from "@/lib/tauri";
import { useThemeSync } from "@/lib/theme";
import { boundaryLabel, cn, formatFullTime, formatRelativeTime } from "@/lib/utils";
import { Alert } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ScrollArea } from "@/components/ui/scroll-area";

type FilterMode = "all" | "pinned" | "live";

const FILTER_OPTIONS: { id: FilterMode; label: string }[] = [
  { id: "all", label: "All" },
  { id: "pinned", label: "Pinned" },
  { id: "live", label: "Live" },
];

export function OverlayApp() {
  useThemeSync();

  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<FilterMode>("all");
  const [rawItems, setRawItems] = useState<EntrySummary[]>([]);
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [detail, setDetail] = useState<EntryDetail | null>(null);
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [updateState, setUpdateState] = useState<UpdateState | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  const searchRef = useRef<HTMLInputElement>(null);
  const itemRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const blurTimerRef = useRef<number | null>(null);
  const searchSeqRef = useRef(0);
  const detailSeqRef = useRef(0);

  const items = useMemo(() => {
    if (filter === "live") {
      return rawItems.filter((item) => item.is_live);
    }
    return rawItems;
  }, [rawItems, filter]);

  useEffect(() => {
    if (selectedIndex >= items.length) {
      setSelectedIndex(Math.max(0, items.length - 1));
    }
  }, [items.length, selectedIndex]);

  const selectedItem = items[selectedIndex] ?? null;

  const refreshStatus = useCallback(async () => {
    try {
      const next = await api.getStatus();
      setStatus(next);
      setErrorBanner(
        next.storage_error ? `Storage unavailable: ${next.storage_error}` : null
      );
    } catch (err) {
      setErrorBanner(String(err));
    }
  }, []);

  const runSearch = useCallback(
    async (searchText: string, mode: FilterMode) => {
      const seq = ++searchSeqRef.current;
      try {
        const rows = await api.searchEntries(
          searchText,
          {
            app_id: null,
            pinned_only: mode === "pinned",
            since_ms: null,
            until_ms: null,
          },
          mode === "live" ? 100 : 50,
          0
        );
        if (seq !== searchSeqRef.current) return;
        setRawItems(rows);
        setErrorBanner((prev) =>
          status?.storage_error ? prev : null
        );
      } catch (err) {
        if (seq === searchSeqRef.current) {
          setErrorBanner(String(err));
        }
      }
    },
    [status?.storage_error]
  );

  // Debounced search fetch.
  useEffect(() => {
    const timer = window.setTimeout(() => {
      void runSearch(query, filter);
    }, 55);
    return () => window.clearTimeout(timer);
  }, [query, filter, runSearch]);

  // Fetch preview detail whenever selected item changes.
  useEffect(() => {
    const targetId = selectedItem?.id ?? null;
    const seq = ++detailSeqRef.current;
    if (targetId === null) {
      setDetail(null);
      return;
    }
    api
      .getEntry(targetId)
      .then((res) => {
        if (seq === detailSeqRef.current) {
          setDetail(res);
        }
      })
      .catch((err) => {
        if (seq === detailSeqRef.current) {
          setErrorBanner(String(err));
        }
      });
  }, [selectedItem?.id, selectedItem?.updated_at_ms, selectedItem?.is_pinned]);

  // Keep selected row visible while navigating with arrow keys.
  useEffect(() => {
    itemRefs.current[selectedIndex]?.scrollIntoView({ block: "nearest" });
  }, [selectedIndex]);

  const hideOverlay = useCallback(async () => {
    try {
      await api.hideCurrentWindow();
    } catch {
      // Ignore hide errors when closing.
    }
  }, []);

  const copyAndHide = useCallback(
    async (id: number) => {
      try {
        await api.copyEntry(id);
        await hideOverlay();
      } catch (err) {
        setErrorBanner(String(err));
      }
    },
    [hideOverlay]
  );

  const togglePin = useCallback(
    async (item: EntrySummary) => {
      try {
        await api.setEntryPinned(item.id, !item.is_pinned);
        await runSearch(query, filter);
      } catch (err) {
        setErrorBanner(String(err));
      }
    },
    [filter, query, runSearch]
  );

  const deleteItem = useCallback(
    async (item: EntrySummary) => {
      try {
        await api.deleteEntry(item.id);
        await runSearch(query, filter);
      } catch (err) {
        setErrorBanner(String(err));
      }
    },
    [filter, query, runSearch]
  );

  // Initial load and Tauri lifecycle events.
  useEffect(() => {
    void refreshStatus();

    const cancelPendingBlur = () => {
      if (blurTimerRef.current !== null) {
        window.clearTimeout(blurTimerRef.current);
        blurTimerRef.current = null;
      }
    };

    const handleBlur = () => {
      cancelPendingBlur();
      // Guard briefly so transient focus flickers during border drag/resize do not dismiss.
      blurTimerRef.current = window.setTimeout(() => {
        if (!document.hasFocus()) {
          void hideOverlay();
        }
      }, 90);
    };

    window.addEventListener("blur", handleBlur);
    window.addEventListener("focus", cancelPendingBlur);

    let unlistenOpen: (() => void) | undefined;
    let unlistenStatus: (() => void) | undefined;
    let unlistenUpdate: (() => void) | undefined;

    api
      .getUpdateState()
      .then((next) => setUpdateState(next))
      .catch(() => {});

    api
      .onOverlayOpened(() => {
        cancelPendingBlur();
        setQuery("");
        setFilter("all");
        setSelectedIndex(0);
        void refreshStatus();
        void runSearch("", "all");
        window.requestAnimationFrame(() => searchRef.current?.focus());
      })
      .then((fn) => {
        unlistenOpen = fn;
      })
      .catch(() => {});

    api
      .onStatusChanged((next) => {
        setStatus(next);
        setErrorBanner(
          next.storage_error ? `Storage unavailable: ${next.storage_error}` : null
        );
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

    return () => {
      cancelPendingBlur();
      window.removeEventListener("blur", handleBlur);
      window.removeEventListener("focus", cancelPendingBlur);
      unlistenOpen?.();
      unlistenStatus?.();
      unlistenUpdate?.();
    };
  }, [hideOverlay, refreshStatus, runSearch]);

  // Global overlay keyboard shortcuts.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        void hideOverlay();
        return;
      }
      if (e.key === "ArrowDown") {
        e.preventDefault();
        if (items.length > 0) {
          setSelectedIndex((prev) => (prev + 1) % items.length);
        }
        return;
      }
      if (e.key === "ArrowUp") {
        e.preventDefault();
        if (items.length > 0) {
          setSelectedIndex((prev) => (prev - 1 + items.length) % items.length);
        }
        return;
      }
      if (e.key === "Enter" && selectedItem) {
        e.preventDefault();
        void copyAndHide(selectedItem.id);
        return;
      }
      if (e.key.toLowerCase() === "p" && (e.ctrlKey || e.metaKey) && selectedItem) {
        e.preventDefault();
        void togglePin(selectedItem);
        return;
      }
      if (
        e.key === "Delete" &&
        document.activeElement !== searchRef.current &&
        selectedItem
      ) {
        e.preventDefault();
        void deleteItem(selectedItem);
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [copyAndHide, deleteItem, hideOverlay, items.length, selectedItem, togglePin]);

  const statusText = status?.paused
    ? "Paused"
    : status?.platform_status.mode === "accessibility_only"
      ? "Active (A11y)"
      : "Active";

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden border border-border bg-background text-foreground">
      {/* Command header */}
      <header className="shrink-0 border-b border-border bg-sidebar">
        <div className="flex items-center gap-2 px-2.5 py-2">
          <div
            data-tauri-drag-region
            title="Drag to move overlay"
            className="flex h-7 w-5 shrink-0 cursor-grab items-center justify-center rounded text-muted-foreground/70 hover:bg-accent hover:text-foreground active:cursor-grabbing"
          >
            <GripVertical data-tauri-drag-region className="size-3.5" />
          </div>

          <Search className="size-4 shrink-0 text-muted-foreground" />
          <input
            ref={searchRef}
            type="text"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setSelectedIndex(0);
            }}
            placeholder="Search recovered drafts, apps, or window titles..."
            autoComplete="off"
            spellCheck={false}
            autoFocus
            className="h-7 min-w-0 flex-1 bg-transparent text-sm text-foreground placeholder:text-muted-foreground focus:outline-none"
          />

          <div
            data-tauri-drag-region
            className="h-7 w-4 shrink-0 cursor-grab active:cursor-grabbing"
            aria-hidden="true"
          />

          {(updateState?.phase === "available" ||
            updateState?.phase === "downloading" ||
            updateState?.phase === "installing") && (
            <button
              type="button"
              onClick={() => void api.openSettingsUpdates()}
              title="Open Updates in Settings"
              className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-full border border-success/35 bg-success/10 px-2 py-0.5 text-[10px] font-medium text-success transition-colors hover:bg-success/20"
            >
              <ArrowDownToLine className="size-3" />
              <span>
                {updateState.phase === "available"
                  ? `v${updateState.available_version ?? ""}`
                  : updateState.phase === "downloading"
                    ? "Updating..."
                    : "Installing..."}
              </span>
            </button>
          )}

          <Badge variant={status?.paused ? "warning" : "success"} className="shrink-0">
            <span
              className={cn(
                "size-1.5 rounded-full",
                status?.paused ? "bg-warning" : "bg-success"
              )}
            />
            {statusText}
          </Badge>
        </div>

        {/* Filter pills */}
        <div className="flex items-center gap-1.5 px-3 pb-2">
          <div className="flex items-center gap-1">
            {FILTER_OPTIONS.map((opt) => (
              <button
                key={opt.id}
                type="button"
                onClick={() => {
                  setFilter(opt.id);
                  setSelectedIndex(0);
                }}
                className={cn(
                  "rounded-md px-2 py-0.5 text-[11px] font-medium transition-colors cursor-pointer",
                  filter === opt.id
                    ? "bg-primary text-primary-foreground"
                    : "text-muted-foreground hover:bg-accent hover:text-foreground"
                )}
              >
                {opt.label}
              </button>
            ))}
          </div>
          <div
            data-tauri-drag-region
            className="h-5 flex-1 cursor-grab active:cursor-grabbing"
            aria-hidden="true"
          />
          <span className="font-mono text-[10px] text-muted-foreground">
            {items.length} {items.length === 1 ? "item" : "items"}
          </span>
        </div>
      </header>

      {errorBanner && (
        <div className="shrink-0 border-b border-border px-3 py-2">
          <Alert variant="danger" className="py-1.5">
            <AlertTriangle />
            <span className="truncate">{errorBanner}</span>
          </Alert>
        </div>
      )}

      {/* Split pane body (collapses vertically below 620px width) */}
      <div className="overlay-split">
        <ScrollArea className="h-full min-h-0">
          <div role="listbox" aria-label="Recovered entries" className="flex flex-col gap-0.5 p-1.5">
            {items.length === 0 ? (
              <div className="flex flex-col items-center justify-center gap-1.5 px-4 py-12 text-center text-xs text-muted-foreground">
                <Search className="size-5 opacity-40" />
                <p>
                  {query.trim()
                    ? "No matching drafts or snapshots."
                    : filter === "pinned"
                      ? "No pinned entries yet."
                      : filter === "live"
                        ? "No active live drafts right now."
                        : "No recovered typing yet."}
                </p>
              </div>
            ) : (
              items.map((item, idx) => {
                const isSelected = idx === selectedIndex;
                return (
                  <button
                    key={item.id}
                    ref={(el) => {
                      itemRefs.current[idx] = el;
                    }}
                    type="button"
                    role="option"
                    aria-selected={isSelected}
                    onMouseEnter={() => setSelectedIndex(idx)}
                    onClick={() => void copyAndHide(item.id)}
                    className={cn(
                      "group flex w-full flex-col gap-1 rounded-md border px-2.5 py-2 text-left transition-colors cursor-pointer",
                      isSelected
                        ? "border-border bg-accent text-accent-foreground"
                        : "border-transparent hover:bg-accent/55"
                    )}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex min-w-0 items-center gap-1.5">
                        <span className="truncate text-[11px] font-semibold text-foreground">
                          {item.app_id || "app"}
                        </span>
                        {item.is_pinned && (
                          <Pin className="size-2.5 shrink-0 text-foreground/70" />
                        )}
                        {item.is_live && (
                          <Radio className="size-2.5 shrink-0 text-success" />
                        )}
                      </div>
                      <span className="shrink-0 font-mono text-[10px] text-muted-foreground">
                        {formatRelativeTime(item.updated_at_ms)}
                      </span>
                    </div>

                    <p className="truncate text-xs text-muted-foreground group-hover:text-foreground/90">
                      {item.preview}
                    </p>
                  </button>
                );
              })
            )}
          </div>
        </ScrollArea>

        {/* Preview pane */}
        <section className="overlay-preview-pane flex min-h-0 flex-col bg-card">
          {detail && selectedItem ? (
            <>
              <div className="flex shrink-0 flex-col gap-1.5 border-b border-border px-3 py-2.5">
                <div className="flex items-center justify-between gap-2">
                  <span className="truncate text-xs font-semibold">
                    {detail.app_id || "app"}
                  </span>
                  <span className="shrink-0 font-mono text-[10px] text-muted-foreground">
                    {[...detail.content].length} chars
                  </span>
                </div>
                {detail.window_title && (
                  <p className="truncate text-[11px] text-muted-foreground">
                    {detail.window_title}
                  </p>
                )}
                <div className="flex flex-wrap items-center gap-1">
                  <Badge variant={detail.verification === "verified" ? "success" : "outline"}>
                    {detail.verification}
                  </Badge>
                  {detail.is_live && <Badge variant="success">Live</Badge>}
                  {detail.is_pinned && <Badge variant="default">Pinned</Badge>}
                  {!detail.is_live && detail.boundary_reason && (
                    <Badge variant="outline">
                      {boundaryLabel(detail.boundary_reason)}
                    </Badge>
                  )}
                  <span className="ml-auto font-mono text-[10px] text-muted-foreground">
                    {formatFullTime(detail.updated_at_ms)}
                  </span>
                </div>
              </div>

              <ScrollArea className="min-h-0 flex-1 select-text">
                <pre className="whitespace-pre-wrap break-words p-3 font-sans text-xs leading-relaxed text-foreground">
                  {detail.content}
                </pre>
              </ScrollArea>

              <div className="flex shrink-0 items-center gap-1.5 border-t border-border bg-sidebar/50 px-3 py-2">
                <Button size="sm" onClick={() => void copyAndHide(detail.id)}>
                  <Copy />
                  Copy
                </Button>
                <Button
                  size="sm"
                  variant="outline"
                  onClick={() => void togglePin(selectedItem)}
                >
                  {selectedItem.is_pinned ? <PinOff /> : <Pin />}
                  {selectedItem.is_pinned ? "Unpin" : "Pin"}
                </Button>
                <Button
                  size="sm"
                  variant="destructive-soft"
                  className="ml-auto"
                  onClick={() => void deleteItem(selectedItem)}
                >
                  <Trash2 />
                  Delete
                </Button>
              </div>
            </>
          ) : (
            <div className="flex h-full items-center justify-center p-4 text-center text-xs text-muted-foreground">
              Select a recovered draft to preview or copy.
            </div>
          )}
        </section>
      </div>

      {/* Footer keyboard hints */}
      <footer className="flex shrink-0 flex-wrap items-center gap-x-3.5 gap-y-1 border-t border-border bg-sidebar px-3 py-1.5 text-[11px] text-muted-foreground">
        <span className="inline-flex items-center gap-1">
          <kbd className="rounded border border-border bg-background px-1 py-0.5 text-[10px] text-foreground">
            Up/Down
          </kbd>
          Select
        </span>
        <span className="inline-flex items-center gap-1">
          <kbd className="rounded border border-border bg-background px-1 py-0.5 text-[10px] text-foreground">
            Enter
          </kbd>
          Copy &amp; Hide
        </span>
        <span className="inline-flex items-center gap-1">
          <kbd className="rounded border border-border bg-background px-1 py-0.5 text-[10px] text-foreground">
            Ctrl+P
          </kbd>
          Pin
        </span>
        <span className="inline-flex items-center gap-1">
          <kbd className="rounded border border-border bg-background px-1 py-0.5 text-[10px] text-foreground">
            Del
          </kbd>
          Delete
        </span>
        <span className="ml-auto inline-flex items-center gap-1">
          <kbd className="rounded border border-border bg-background px-1 py-0.5 text-[10px] text-foreground">
            Esc
          </kbd>
          Close
        </span>
      </footer>
    </div>
  );
}
