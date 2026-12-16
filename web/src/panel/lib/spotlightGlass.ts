import { invoke } from "../../shared/tauri";

export type GlassRect = {
  x: number;
  y: number;
  width: number;
  height: number;
  radius: number;
};

function readRect(el: Element | null, radius: number): GlassRect | null {
  if (!el) return null;
  const r = el.getBoundingClientRect();
  if (r.width < 1 || r.height < 1) return null;
  return {
    x: r.left,
    y: r.top,
    width: r.width,
    height: r.height,
    radius,
  };
}

function resolvedTheme(): string {
  const t = document.documentElement.getAttribute("data-theme");
  if (t === "light" || t === "dark") return t;
  return window.matchMedia?.("(prefers-color-scheme: light)")?.matches
    ? "light"
    : "dark";
}

/** Push capsule (+ body when expanded) frames to native shaped vibrancy. */
export function syncSpotlightGlass(): void {
  try {
    if (!window.__TAURI__?.core?.invoke) return;
    const capsule = readRect(document.querySelector(".search-capsule"), 14);
    const body = readRect(
      document.querySelector('[data-testid="spotlight-body"]'),
      16
    );
    void invoke<boolean>("set_spotlight_glass", {
      theme: resolvedTheme(),
      windowHeight: window.innerHeight,
      capsule,
      body,
    })
      .then((applied) => {
        if (applied) document.documentElement.dataset.nativeGlass = "1";
        else delete document.documentElement.dataset.nativeGlass;
      })
      .catch(() => {
        delete document.documentElement.dataset.nativeGlass;
      });
  } catch {
    /* headless */
  }
}
