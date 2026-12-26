import { useEffect, useState, useCallback } from "react";
import { api, type ThemeMode } from "./tauri";

export const THEME_STORAGE_KEY = "typing-mirror-theme";

function normalizeThemeMode(value: unknown): ThemeMode {
  return value === "light" || value === "dark" || value === "system"
    ? value
    : "system";
}

export function readStoredTheme(): ThemeMode {
  try {
    return normalizeThemeMode(localStorage.getItem(THEME_STORAGE_KEY));
  } catch {
    return "system";
  }
}

export function applyThemeToDocument(mode: ThemeMode): void {
  const prefersDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
  const isDark = mode === "dark" || (mode === "system" && prefersDark);
  document.documentElement.classList.toggle("dark", isDark);
  document.documentElement.style.colorScheme = isDark ? "dark" : "light";
  try {
    localStorage.setItem(THEME_STORAGE_KEY, mode);
  } catch {
    // Ignore storage write failures.
  }
}

export function useThemeSync(onModeChange?: (mode: ThemeMode) => void) {
  const [theme, setThemeState] = useState<ThemeMode>(() => readStoredTheme());

  const applyLocal = useCallback(
    (mode: ThemeMode) => {
      const normalized = normalizeThemeMode(mode);
      setThemeState(normalized);
      applyThemeToDocument(normalized);
      onModeChange?.(normalized);
    },
    [onModeChange]
  );

  useEffect(() => {
    let active = true;
    applyThemeToDocument(readStoredTheme());

    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const handleMediaChange = () => {
      const current = readStoredTheme();
      if (current === "system") {
        applyThemeToDocument("system");
      }
    };
    mq.addEventListener("change", handleMediaChange);

    // Sync initial persisted theme from Rust config.json (source of truth).
    api
      .getConfig()
      .then((cfg) => {
        if (active) {
          applyLocal(cfg.theme);
        }
      })
      .catch(() => {
        // Keep localStorage fallback if config IPC fails transiently.
      });

    let unlisten: (() => void) | undefined;
    api
      .onThemeChanged((next) => {
        if (active) {
          applyLocal(next);
        }
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});

    return () => {
      active = false;
      mq.removeEventListener("change", handleMediaChange);
      unlisten?.();
    };
  }, [applyLocal]);

  const setTheme = useCallback(
    async (mode: ThemeMode) => {
      const prev = theme;
      applyLocal(mode);
      try {
        const persisted = await api.setTheme(mode);
        applyLocal(persisted);
        return persisted;
      } catch (err) {
        applyLocal(prev);
        throw err;
      }
    },
    [applyLocal, theme]
  );

  return { theme, setTheme };
}
