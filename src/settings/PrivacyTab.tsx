import { useEffect, useState } from "react";
import { Save, ShieldCheck } from "lucide-react";
import type { AppConfig, PolicyMode, PrivacyConfig } from "@/lib/tauri";
import { cn } from "@/lib/utils";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Switch } from "@/components/ui/switch";
import { RuleListEditor } from "./RuleListEditor";

const POLICY_OPTIONS: { value: PolicyMode; title: string; summary: string }[] = [
  {
    value: "tiered",
    title: "Tiered default",
    summary: "Allow verified fields by blocklist; require allowlist for unverified hook fallback.",
  },
  {
    value: "blocklist_only",
    title: "Blocklist only",
    summary: "Capture all fields except mandatory OS password drops and blocked rules.",
  },
  {
    value: "allowlist_only",
    title: "Allowlist only",
    summary: "Only capture text from apps and windows matched by the global allowlist.",
  },
];

interface PrivacyTabProps {
  config: AppConfig | null;
  onSave: (nextPrivacy: PrivacyConfig) => Promise<void>;
}

export function PrivacyTab({ config, onSave }: PrivacyTabProps) {
  const [draft, setDraft] = useState<PrivacyConfig | null>(
    config ? config.privacy : null
  );
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (config && !draft) {
      setDraft(config.privacy);
    }
  }, [config, draft]);

  if (!draft) {
    return (
      <div className="p-6 text-xs text-muted-foreground">
        Loading privacy rules...
      </div>
    );
  }

  const update = <K extends keyof PrivacyConfig>(key: K, value: PrivacyConfig[K]) => {
    setDraft((prev) => (prev ? { ...prev, [key]: value } : prev));
  };

  const handleSave = async () => {
    setError(null);
    setSaving(true);
    try {
      await onSave(draft);
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="flex max-w-3xl flex-col gap-5 pb-6">
      <header className="space-y-1">
        <h1 className="text-lg font-semibold tracking-tight">Privacy Gate</h1>
        <p className="text-xs text-muted-foreground">
          OS-reported password fields and macOS Secure Input are always dropped. Changes apply immediately without restarting.
        </p>
      </header>

      <Alert variant="neutral">
        <ShieldCheck className="text-success" />
        <AlertDescription>
          DraftKeep excludes its own process ID and app identifier automatically, so searches in the Quick Overlay and edits in Settings are never recorded.
        </AlertDescription>
      </Alert>

      {/* Policy Mode */}
      <section className="space-y-2">
        <h2 className="text-xs font-semibold text-foreground">Policy mode</h2>
        <RadioGroup
          value={draft.policy_mode}
          onValueChange={(val) => update("policy_mode", val as PolicyMode)}
          className="grid gap-2 md:grid-cols-3"
        >
          {POLICY_OPTIONS.map((opt) => {
            const active = draft.policy_mode === opt.value;
            return (
              <Label
                key={opt.value}
                htmlFor={`policy-${opt.value}`}
                className={cn(
                  "flex cursor-pointer flex-col gap-1.5 rounded-lg border p-3 transition-colors",
                  active
                    ? "border-primary bg-accent/60"
                    : "border-border bg-card hover:bg-accent/35"
                )}
              >
                <div className="flex items-center gap-2">
                  <RadioGroupItem value={opt.value} id={`policy-${opt.value}`} />
                  <span className="text-xs font-semibold">{opt.title}</span>
                </div>
                <span className="pl-6 text-[11px] font-normal leading-relaxed text-muted-foreground">
                  {opt.summary}
                </span>
              </Label>
            );
          })}
        </RadioGroup>
      </section>

      {/* Default Exclusion Toggles */}
      <Card className="divide-y divide-border p-0 shadow-none">
        {[
          {
            id: "excl-pw",
            title: "Exclude default password managers",
            desc: "Blocks Bitwarden, 1Password, KeePass, Keychain Access, and similar apps.",
            checked: draft.exclude_password_managers,
            onChange: (v: boolean) => update("exclude_password_managers", v),
          },
          {
            id: "excl-term",
            title: "Exclude default terminal emulators",
            desc: "Guards sudo, SSH, and CLI token prompts from capture.",
            checked: draft.exclude_terminals,
            onChange: (v: boolean) => update("exclude_terminals", v),
          },
          {
            id: "excl-incog",
            title: "Exclude incognito and private browser windows",
            desc: "Matches browser private-browsing window title patterns.",
            checked: draft.exclude_incognito_windows,
            onChange: (v: boolean) => update("exclude_incognito_windows", v),
          },
          {
            id: "allow-unverified",
            title: "Allow unverified hook-fallback capture globally",
            desc: "Not recommended. Prefer adding specific apps to the fallback allowlist below.",
            checked: draft.allow_unverified_fallback,
            onChange: (v: boolean) => update("allow_unverified_fallback", v),
          },
        ].map((row) => (
          <div key={row.id} className="flex items-center justify-between gap-4 px-4 py-3">
            <div className="space-y-0.5">
              <Label htmlFor={row.id} className="cursor-pointer font-medium">
                {row.title}
              </Label>
              <p className="text-[11px] text-muted-foreground">{row.desc}</p>
            </div>
            <Switch id={row.id} checked={row.checked} onCheckedChange={row.onChange} />
          </div>
        ))}
      </Card>

      {/* Rule List Builders */}
      <section className="space-y-3">
        <h2 className="text-xs font-semibold text-foreground">Rule lists</h2>

        <RuleListEditor
          id="blocklist"
          title="Explicit blocklist"
          description="Always dropped after OS password checks, regardless of policy mode."
          placeholder="*bank*"
          rules={draft.explicit_blocklist}
          onChange={(next) => update("explicit_blocklist", next)}
        />
        <RuleListEditor
          id="fallback-allow"
          title="Unverified fallback allowlist"
          description="Used in Tiered mode to permit hook-fallback apps that lack OS field verification."
          placeholder="figma.exe"
          rules={draft.fallback_allowlist}
          onChange={(next) => update("fallback_allowlist", next)}
        />
        <RuleListEditor
          id="global-allow"
          title="Global allowlist"
          description="Only matched contexts are captured when Allowlist Only mode is active."
          placeholder="slack.exe"
          rules={draft.global_allowlist}
          onChange={(next) => update("global_allowlist", next)}
        />
        <RuleListEditor
          id="pw-rules"
          title="Password manager patterns"
          description="Active when password manager exclusion is enabled."
          placeholder="*bitwarden*"
          rules={draft.password_manager_rules}
          onChange={(next) => update("password_manager_rules", next)}
        />
        <RuleListEditor
          id="term-rules"
          title="Terminal emulator patterns"
          description="Active when terminal exclusion is enabled."
          placeholder="windowsterminal*"
          rules={draft.terminal_rules}
          onChange={(next) => update("terminal_rules", next)}
        />
        <RuleListEditor
          id="incog-rules"
          title="Incognito / private title patterns"
          description="Active when private window exclusion is enabled."
          placeholder="*incognito*"
          rules={draft.incognito_rules}
          onChange={(next) => update("incognito_rules", next)}
        />
      </section>

      <div className="flex flex-wrap items-center gap-3 pt-1">
        <Button size="lg" disabled={saving} onClick={() => void handleSave()}>
          <Save />
          {saving ? "Saving..." : "Save Privacy Rules"}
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
