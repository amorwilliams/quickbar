import { invoke, listen } from "./tauri";

export type ThemePreference = "follow_system" | "light" | "dark";
export type ResolvedTheme = "light" | "dark";

export const THEME_BG: Record<ResolvedTheme, string> = {
  light: "#f5f6f8",
  dark: "#15171c",
};

const LS_KEY = "quickbar.themePreference";

let currentPreference: ThemePreference = "follow_system";
let media: MediaQueryList | null = null;
let mediaHandler: ((ev: MediaQueryListEvent) => void) | null = null;
let started = false;

export function normalizePreference(raw: unknown): ThemePreference {
  const s = String(raw || "")
    .trim()
    .toLowerCase();
  if (s === "light") return "light";
  if (s === "dark") return "dark";
  if (
    s === "follow_system" ||
    s === "follow" ||
    s === "system" ||
    s === "auto"
  ) {
    return "follow_system";
  }
  return "follow_system";
}

export function resolveTheme(preference: ThemePreference): ResolvedTheme {
  if (preference === "light") return "light";
  if (preference === "dark") return "dark";
  try {
    return window.matchMedia("(prefers-color-scheme: dark)").matches
      ? "dark"
      : "light";
  } catch {
    return "dark";
  }
}

function cachePreference(preference: ThemePreference) {
  try {
    localStorage.setItem(LS_KEY, preference);
  } catch {
    /* ignore */
  }
}

export function readCachedPreference(): ThemePreference | null {
  try {
    const raw = localStorage.getItem(LS_KEY);
    return raw ? normalizePreference(raw) : null;
  } catch {
    return null;
  }
}

/** First-paint helper (inline HTML script can call the same logic). */
export function paintDocumentTheme(resolved: ResolvedTheme) {
  const root = document.documentElement;
  root.dataset.theme = resolved;
  root.style.colorScheme = resolved;
  root.style.background = THEME_BG[resolved];
  if (document.body) {
    document.body.style.background = THEME_BG[resolved];
  }
  const app = document.getElementById("app");
  if (app) app.style.background = THEME_BG[resolved];
}

async function syncNativeBackground(resolved: ResolvedTheme) {
  try {
    await invoke("set_window_background", { theme: resolved });
  } catch {
    /* headless / before tauri ready */
  }
}

function detachMedia() {
  if (media && mediaHandler) {
    try {
      media.removeEventListener("change", mediaHandler);
    } catch {
      /* older Safari */
      media.removeListener?.(mediaHandler);
    }
  }
  media = null;
  mediaHandler = null;
}

function attachMediaIfNeeded() {
  detachMedia();
  if (currentPreference !== "follow_system") return;
  try {
    media = window.matchMedia("(prefers-color-scheme: dark)");
    mediaHandler = () => {
      if (currentPreference !== "follow_system") return;
      void applyThemePreference(currentPreference, { persistCache: false });
    };
    media.addEventListener("change", mediaHandler);
  } catch {
    /* ignore */
  }
}

export async function applyThemePreference(
  preference: ThemePreference,
  opts: { persistCache?: boolean; syncNative?: boolean } = {}
) {
  const { persistCache = true, syncNative = true } = opts;
  currentPreference = preference;
  if (persistCache) cachePreference(preference);
  const resolved = resolveTheme(preference);
  paintDocumentTheme(resolved);
  attachMediaIfNeeded();
  if (syncNative) await syncNativeBackground(resolved);
  return resolved;
}

export function getCurrentPreference(): ThemePreference {
  return currentPreference;
}

export function getResolvedTheme(): ResolvedTheme {
  return resolveTheme(currentPreference);
}

/** Boot theme for panel / settings / wizard windows. */
export async function bootTheme(): Promise<ResolvedTheme> {
  // Optimistic paint from cache or system before IPC returns.
  const cached = readCachedPreference();
  if (cached) {
    await applyThemePreference(cached, { persistCache: false, syncNative: false });
  } else {
    await applyThemePreference("follow_system", {
      persistCache: false,
      syncNative: false,
    });
  }

  try {
    const st = (await invoke("get_theme")) as {
      preference?: string;
      preferenceId?: string;
    };
    const pref = normalizePreference(st?.preferenceId || st?.preference);
    return await applyThemePreference(pref);
  } catch {
    return await applyThemePreference(currentPreference);
  }
}

/** Listen for cross-window theme changes (settings → panel/wizard). */
export async function watchThemeChanges() {
  if (started) return;
  started = true;
  try {
    await listen("theme-changed", (ev) => {
      const payload = (ev?.payload || {}) as {
        preference?: string;
        preferenceId?: string;
      };
      const pref = normalizePreference(
        payload.preferenceId || payload.preference
      );
      void applyThemePreference(pref);
    });
  } catch {
    /* ignore */
  }
}

export async function setThemePreference(
  preference: ThemePreference
): Promise<{ preference: ThemePreference; resolved: ResolvedTheme }> {
  const pref = normalizePreference(preference);
  try {
    await invoke("set_theme", { preference: pref });
  } catch {
    /* still apply locally in mocks */
  }
  const resolved = await applyThemePreference(pref);
  return { preference: pref, resolved };
}
