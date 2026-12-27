import { useCallback, useEffect, useState } from "react";
import {
  Check,
  Copy,
  Pin,
  PinOff,
  Radio,
  RefreshCw,
  Search,
  Trash2,
} from "lucide-react";
import { api, type EntryDetail, type EntrySummary } from "@/lib/tauri";
import { boundaryLabel, cn, formatFullTime } from "@/lib/utils";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Switch } from "@/components/ui/switch";
import { useToast } from "@/components/ui/toast";

interface HistoryTabProps {
  refreshSignal: number;
  initialQuery?: string;
  onDataChanged: () => void;
}

export function HistoryTab({
  refreshSignal,
  initialQuery,
  onDataChanged,
}: HistoryTabProps) {
  const toast = useToast();
  const [query, setQuery] = useState(initialQuery ?? "");

  useEffect(() => {
    if (initialQuery !== undefined) {
      setQuery(initialQuery);
    }
  }, [initialQuery]);
  const [appFilter, setAppFilter] = useState("");
  const [pinnedOnly, setPinnedOnly] = useState(false);
  const [rows, setRows] = useState<EntrySummary[]>([]);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [detail, setDetail] = useState<EntryDetail | null>(null);
  const [copiedId, setCopiedId] = useState<number | null>(null);

  const loadRows = useCallback(async () => {
    try {
      const next = await api.searchEntries(
        query,
        {
          app_id: appFilter.trim() || null,
          pinned_only: pinnedOnly,
          since_ms: null,
          until_ms: null,
        },
        200,
        0
      );
      setRows(next);
      setSelectedId((prev) =>
        prev !== null && next.some((item) => item.id === prev) ? prev : null
      );
    } catch (err) {
      toast.push(String(err), "error");
    }
  }, [appFilter, pinnedOnly, query, toast]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void loadRows();
    }, 60);
    return () => window.clearTimeout(timer);
  }, [loadRows, refreshSignal]);

  useEffect(() => {
    if (selectedId === null) {
      setDetail(null);
      return;
    }
    let active = true;
    api
      .getEntry(selectedId)
      .then((res) => {
        if (active) setDetail(res);
      })
      .catch((err) => {
        if (active) toast.push(String(err), "error");
      });
    return () => {
      active = false;
    };
  }, [selectedId, refreshSignal, toast]);

  const handleCopy = async () => {
    if (!detail) return;
    try {
      await api.copyEntry(detail.id);
      setCopiedId(detail.id);
      toast.push("Copied to clipboard.");
      window.setTimeout(() => {
        setCopiedId((cur) => (cur === detail.id ? null : cur));
      }, 1500);
    } catch (err) {
      toast.push(String(err), "error");
    }
  };

  const handlePin = async () => {
    if (!detail) return;
    try {
      await api.setEntryPinned(detail.id, !detail.is_pinned);
      const refreshed = await api.getEntry(detail.id);
      setDetail(refreshed);
      await loadRows();
      onDataChanged();
    } catch (err) {
      toast.push(String(err), "error");
    }
  };

  const handleDelete = async () => {
    if (!detail) return;
    try {
      await api.deleteEntry(detail.id);
      setSelectedId(null);
      setDetail(null);
      await loadRows();
      onDataChanged();
      toast.push("Entry deleted.");
    } catch (err) {
      toast.push(String(err), "error");
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-4">
      <header className="space-y-3">
        <div>
          <h1 className="text-lg font-semibold tracking-tight">Recovered History</h1>
          <p className="text-xs text-muted-foreground">
            Browse, filter, inspect, pin, and copy encrypted local drafts and snapshots.
          </p>
        </div>

        <Card className="flex flex-wrap items-center gap-2.5 p-2.5 shadow-none">
          <div className="relative min-w-[200px] flex-1">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground" />
            <Input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search text, app, or window title..."
              className="pl-8"
            />
          </div>

          <Input
            value={appFilter}
            onChange={(e) => setAppFilter(e.target.value)}
            placeholder="Filter app ID..."
            className="w-40"
          />

          <div className="flex items-center gap-2 px-1">
            <Switch
              id="hist-pinned-switch"
              checked={pinnedOnly}
              onCheckedChange={setPinnedOnly}
            />
            <Label htmlFor="hist-pinned-switch" className="text-xs text-muted-foreground cursor-pointer">
              Pinned only
            </Label>
          </div>

          <Button variant="outline" size="default" onClick={() => void loadRows()}>
            <RefreshCw />
            Refresh
          </Button>
        </Card>
      </header>

      <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 md:grid-cols-[310px_1fr]">
        <Card className="flex min-h-[120px] flex-col overflow-hidden shadow-none md:min-h-[260px]">
          <ScrollArea className="h-full">
            {rows.length === 0 ? (
              <div className="flex flex-col items-center justify-center gap-1.5 px-4 py-14 text-center text-xs text-muted-foreground">
                <Search className="size-5 opacity-40" />
                <p>No entries match your filter.</p>
              </div>
            ) : (
              <div className="flex flex-col divide-y divide-border">
                {rows.map((item) => {
                  const selected = item.id === selectedId;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => setSelectedId(item.id)}
                      className={cn(
                        "flex w-full flex-col gap-1 px-3 py-2.5 text-left transition-colors cursor-pointer",
                        selected ? "bg-accent" : "hover:bg-accent/50"
                      )}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex min-w-0 items-center gap-1.5">
                          <span className="truncate text-xs font-semibold">
                            {item.app_id || "app"}
                          </span>
                          {item.is_pinned && (
                            <Pin className="size-3 shrink-0 text-muted-foreground" />
                          )}
                          {item.is_live && (
                            <Radio className="size-3 shrink-0 text-success" />
                          )}
                        </div>
                        <span className="shrink-0 font-mono text-[10px] text-muted-foreground">
                          {new Date(item.updated_at_ms).toLocaleTimeString([], {
                            hour: "2-digit",
                            minute: "2-digit",
                          })}
                        </span>
                      </div>
                      <p className="truncate text-xs text-muted-foreground">
                        {item.preview}
                      </p>
                    </button>
                  );
                })}
              </div>
            )}
          </ScrollArea>
        </Card>

        <Card className="flex min-h-[260px] flex-col overflow-hidden shadow-none">
          {detail ? (
            <>
              <div className="flex flex-col gap-2 border-b border-border px-4 py-3">
                <div className="flex items-center justify-between gap-2">
                  <div className="min-w-0">
                    <h2 className="truncate text-sm font-semibold">
                      {detail.app_id || "app"}{" "}
                      <span className="font-normal text-muted-foreground">
                        ({detail.process_name})
                      </span>
                    </h2>
                    <p className="truncate text-xs text-muted-foreground">
                      {detail.window_title || "(untitled window)"}
                    </p>
                  </div>
                  <span className="shrink-0 font-mono text-[11px] text-muted-foreground">
                    {[...detail.content].length} chars
                  </span>
                </div>

                <div className="flex flex-wrap items-center gap-1.5">
                  <Badge variant={detail.verification === "verified" ? "success" : "outline"}>
                    {detail.verification}
                  </Badge>
                  {detail.is_live && <Badge variant="success">Live draft</Badge>}
                  {detail.is_pinned && <Badge variant="default">Pinned</Badge>}
                  {!detail.is_live && detail.boundary_reason && (
                    <Badge variant="outline">
                      {boundaryLabel(detail.boundary_reason)}
                    </Badge>
                  )}
                  <span className="ml-auto font-mono text-[11px] text-muted-foreground">
                    {formatFullTime(detail.updated_at_ms)}
                  </span>
                </div>
              </div>

              <ScrollArea className="min-h-0 flex-1">
                <pre
                  dir="auto"
                  className="whitespace-pre-wrap break-words p-4 font-sans text-xs leading-relaxed text-foreground select-text"
                >
                  {detail.content}
                </pre>
              </ScrollArea>

              <div className="flex flex-wrap items-center gap-2 border-t border-border bg-sidebar/50 px-4 py-2.5">
                <Button onClick={() => void handleCopy()}>
                  {copiedId === detail.id ? <Check /> : <Copy />}
                  {copiedId === detail.id ? "Copied" : "Copy to Clipboard"}
                </Button>
                <Button variant="outline" onClick={() => void handlePin()}>
                  {detail.is_pinned ? <PinOff /> : <Pin />}
                  {detail.is_pinned ? "Unpin" : "Pin"}
                </Button>
                <Button
                  variant="destructive-soft"
                  className="ml-auto"
                  onClick={() => void handleDelete()}
                >
                  <Trash2 />
                  Delete
                </Button>
              </div>
            </>
          ) : (
            <div className="flex h-full items-center justify-center p-6 text-center text-xs text-muted-foreground">
              Select an entry from the list to inspect full text, metadata, or actions.
            </div>
          )}
        </Card>
      </div>
    </div>
  );
}
