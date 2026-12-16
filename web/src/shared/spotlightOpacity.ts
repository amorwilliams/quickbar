import { invoke, listen } from "./tauri";

const LS_KEY = "quickbar.spotlightOpacity";
export const DEFAULT_SPOTLIGHT_OPACITY = 93;
export const MIN_SPOTLIGHT_OPACITY = 55;
export const MAX_SPOTLIGHT_OPACITY = 100;

export function clampSpotlightOpacity(raw: number): number {
  if (!Number.isFinite(raw)) return DEFAULT_SPOTLIGHT_OPACITY;
  return Math.min(
    MAX_SPOTLIGHT_OPACITY,
    Math.max(MIN_SPOTLIGHT_OPACITY, Math.round(raw))
  );
}

/** Apply opacity as CSS `--spotlight-opacity` (0–1) on the document root. */
export function applySpotlightOpacity(percent: number): number {
  const p = clampSpotlightOpacity(percent);
  const root = document.documentElement;
  root.style.setProperty("--spotlight-opacity", String(p / 100));
  root.dataset.spotlightOpacity = String(p);
  try {
    localStorage.setItem(LS_KEY, String(p));
  } catch {
    /* ignore */
  }
  return p;
}

export function readCachedSpotlightOpacity(): number {
  try {
    const raw = localStorage.getItem(LS_KEY);
    if (raw != null && raw !== "") {
      return clampSpotlightOpacity(Number.parseInt(raw, 10));
    }
  } catch {
    /* ignore */
  }
  return DEFAULT_SPOTLIGHT_OPACITY;
}

/** Boot: cache first (avoid flash), then sync from prefs. */
export async function bootSpotlightOpacity(): Promise<number> {
  const cached = applySpotlightOpacity(readCachedSpotlightOpacity());
  try {
    const percent = await invoke<number>("get_spotlight_opacity");
    const n = Number(percent);
    // Ignore null/0 from headless mocks that return null before installMockInvokeIfNeeded.
    if (!Number.isFinite(n) || n <= 0) return cached;
    return applySpotlightOpacity(n);
  } catch {
    return cached;
  }
}

export async function setSpotlightOpacity(percent: number): Promise<number> {
  const next = clampSpotlightOpacity(percent);
  applySpotlightOpacity(next);
  try {
    const saved = await invoke<number>("set_spotlight_opacity", { percent: next });
    return applySpotlightOpacity(Number(saved));
  } catch {
    return next;
  }
}

export async function watchSpotlightOpacityChanges(): Promise<() => void> {
  try {
    return await listen("spotlight-opacity-changed", (ev) => {
      const payload = (ev as { payload?: { percent?: number; opacity?: number } })
        ?.payload;
      const raw = payload?.percent ?? payload?.opacity;
      if (raw != null) applySpotlightOpacity(Number(raw));
    });
  } catch {
    return () => {};
  }
}
