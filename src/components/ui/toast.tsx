import * as React from "react";
import { CheckCircle2, AlertCircle, X } from "lucide-react";
import { cn } from "@/lib/utils";

type ToastKind = "success" | "error" | "info";

interface ToastEntry {
  id: number;
  message: string;
  kind: ToastKind;
}

interface ToastContextValue {
  push: (message: string, kind?: ToastKind) => void;
}

const ToastContext = React.createContext<ToastContextValue | null>(null);

export function ToastProvider({
  children,
  mobileOffset = false,
}: {
  children: React.ReactNode;
  mobileOffset?: boolean;
}) {
  const [entries, setEntries] = React.useState<ToastEntry[]>([]);
  const nextId = React.useRef(1);

  const dismiss = React.useCallback((id: number) => {
    setEntries((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const push = React.useCallback(
    (message: string, kind: ToastKind = "success") => {
      const id = nextId.current++;
      setEntries((prev) => [...prev.slice(-2), { id, message, kind }]);
      window.setTimeout(() => dismiss(id), 3800);
    },
    [dismiss]
  );

  const value = React.useMemo(() => ({ push }), [push]);

  return (
    <ToastContext.Provider value={value}>
      {children}
      <div
        aria-live="polite"
        className={cn(
          "pointer-events-none fixed right-4 z-50 flex w-80 max-w-[calc(100vw-2rem)] flex-col gap-2",
          mobileOffset
            ? "bottom-[calc(4.75rem+env(safe-area-inset-bottom))]"
            : "bottom-4"
        )}
      >
        {entries.map((entry) => (
          <div
            key={entry.id}
            role="status"
            className={cn(
              "toast-enter pointer-events-auto flex items-start gap-2 rounded-lg border px-3 py-2.5 text-xs shadow-lg",
              entry.kind === "error"
                ? "border-destructive/35 bg-card text-destructive"
                : entry.kind === "success"
                  ? "border-border bg-card text-foreground"
                  : "border-border bg-card text-muted-foreground"
            )}
          >
            {entry.kind === "error" ? (
              <AlertCircle className="mt-0.5 size-3.5 shrink-0 text-destructive" />
            ) : (
              <CheckCircle2 className="mt-0.5 size-3.5 shrink-0 text-success" />
            )}
            <span className="flex-1 leading-relaxed">{entry.message}</span>
            <button
              type="button"
              onClick={() => dismiss(entry.id)}
              aria-label="Dismiss notification"
              className="rounded-sm p-0.5 text-muted-foreground hover:bg-accent hover:text-foreground cursor-pointer"
            >
              <X className="size-3" />
            </button>
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  );
}

export function useToast() {
  const ctx = React.useContext(ToastContext);
  if (!ctx) {
    throw new Error("useToast must be used within ToastProvider");
  }
  return ctx;
}
