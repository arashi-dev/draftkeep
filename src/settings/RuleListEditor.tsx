import { useState } from "react";
import { Plus, X, Code2, ListFilter } from "lucide-react";
import type { MatchField, RulePattern } from "@/lib/tauri";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";

const FIELD_LABELS: Record<MatchField, string> = {
  any: "Any field",
  app_id: "App ID",
  process_name: "Process",
  window_title: "Window title",
};

const VALID_FIELDS: MatchField[] = [
  "any",
  "app_id",
  "process_name",
  "window_title",
];

function serializeRules(rules: RulePattern[]): string {
  return rules.map((r) => `${r.field || "any"}:${r.pattern}`).join("\n");
}

function parseRules(raw: string): RulePattern[] {
  return raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean)
    .map((line) => {
      const idx = line.indexOf(":");
      if (idx > 0) {
        const prefix = line.slice(0, idx).trim() as MatchField;
        const rest = line.slice(idx + 1).trim();
        if (VALID_FIELDS.includes(prefix)) {
          return { field: prefix, pattern: rest };
        }
      }
      return { field: "any", pattern: line };
    });
}

interface RuleListEditorProps {
  id: string;
  title: string;
  description: string;
  placeholder: string;
  rules: RulePattern[];
  onChange: (next: RulePattern[]) => void;
}

export function RuleListEditor({
  id,
  title,
  description,
  placeholder,
  rules,
  onChange,
}: RuleListEditorProps) {
  const [rawMode, setRawMode] = useState(false);
  const [rawText, setRawText] = useState("");
  const [field, setField] = useState<MatchField>("window_title");
  const [pattern, setPattern] = useState("");

  const toggleRawMode = () => {
    if (!rawMode) {
      setRawText(serializeRules(rules));
      setRawMode(true);
    } else {
      onChange(parseRules(rawText));
      setRawMode(false);
    }
  };

  const addRule = () => {
    const trimmed = pattern.trim();
    if (!trimmed) return;
    onChange([...rules, { field, pattern: trimmed }]);
    setPattern("");
  };

  const removeRule = (index: number) => {
    onChange(rules.filter((_, i) => i !== index));
  };

  return (
    <div className="flex flex-col gap-2.5 rounded-lg border border-border bg-card p-3.5">
      <div className="flex items-start justify-between gap-2">
        <div className="space-y-0.5">
          <Label htmlFor={`${id}-pattern`} className="text-xs font-semibold">
            {title}
          </Label>
          <p className="text-[11px] text-muted-foreground">{description}</p>
        </div>
        <Button
          size="sm"
          variant="ghost"
          onClick={toggleRawMode}
          className="shrink-0 text-muted-foreground"
        >
          {rawMode ? <ListFilter /> : <Code2 />}
          {rawMode ? "Visual" : "Raw"}
        </Button>
      </div>

      {rawMode ? (
        <div className="space-y-1.5">
          <Textarea
            id={`${id}-raw`}
            rows={5}
            value={rawText}
            onChange={(e) => {
              const value = e.target.value;
              setRawText(value);
              onChange(parseRules(value));
            }}
            placeholder={`field:pattern (any, app_id, process_name, window_title)\n${placeholder}`}
          />
          <p className="text-[10px] text-muted-foreground">
            One rule per line using <code className="font-mono">field:pattern</code>{" "}
            syntax. Changes sync live with Visual mode.
          </p>
        </div>
      ) : (
        <>
          <div className="flex flex-wrap items-center gap-2 sm:flex-nowrap">
            <Select
              value={field}
              onValueChange={(val) => setField(val as MatchField)}
            >
              <SelectTrigger className="w-36 shrink-0" aria-label={`${title} match field`}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {VALID_FIELDS.map((key) => (
                  <SelectItem key={key} value={key}>
                    {FIELD_LABELS[key]}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>

            <Input
              id={`${id}-pattern`}
              value={pattern}
              onChange={(e) => setPattern(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  addRule();
                }
              }}
              placeholder={placeholder}
              className="min-w-[180px] flex-1 font-mono"
            />

            <Button size="default" variant="secondary" onClick={addRule}>
              <Plus />
              Add
            </Button>
          </div>

          {rules.length === 0 ? (
            <p className="rounded-md border border-dashed border-border px-2.5 py-2 text-[11px] text-muted-foreground">
              No rules configured.
            </p>
          ) : (
            <div className="flex flex-wrap gap-1.5">
              {rules.map((rule, idx) => (
                <span
                  key={`${rule.field}-${rule.pattern}-${idx}`}
                  className="inline-flex max-w-full items-center gap-1.5 rounded-md border border-border bg-secondary/70 py-1 pl-2 pr-1 text-[11px]"
                >
                  <span className="text-[10px] font-medium text-muted-foreground">
                    {FIELD_LABELS[rule.field] ?? rule.field}
                  </span>
                  <span className="truncate font-mono text-foreground">
                    {rule.pattern}
                  </span>
                  <button
                    type="button"
                    onClick={() => removeRule(idx)}
                    aria-label={`Remove rule ${rule.field}:${rule.pattern}`}
                    className="rounded-sm p-0.5 text-muted-foreground hover:bg-destructive/15 hover:text-destructive cursor-pointer"
                  >
                    <X className="size-3" />
                  </button>
                </span>
              ))}
            </div>
          )}
        </>
      )}
    </div>
  );
}
