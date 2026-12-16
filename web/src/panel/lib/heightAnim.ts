/** Shared height animation helpers for panel expand/collapse. */

export const HEIGHT_ANIM_MS = 180;
export const HEIGHT_ANIM_ALL_MS = 140;
/** Spotlight window height (collapsed ↔ results ↔ full / tab). */
export const WINDOW_HEIGHT_ANIM_MS = 200;
export const WINDOW_HEIGHT_ANIM_SHORT_MS = 120;

export type HeightAnimItem = {
  el: HTMLElement;
  from: number;
  to: number;
};

export function prefersReducedMotion(): boolean {
  try {
    return window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches ?? false;
  } catch {
    return false;
  }
}

/** Natural content height even when the element is height-constrained. */
export function measureContentHeight(el: HTMLElement): number {
  return Math.max(0, el.scrollHeight);
}

export function prepareOpenFrame(el: HTMLElement): number {
  el.style.display = "";
  el.style.overflow = "hidden";
  el.style.height = "0px";
  el.style.opacity = "0";
  return measureContentHeight(el);
}

export function prepareCloseFrame(el: HTMLElement): number {
  const from = el.offsetHeight || measureContentHeight(el);
  el.style.display = "";
  el.style.overflow = "hidden";
  el.style.height = `${from}px`;
  el.style.opacity = "1";
  return from;
}

export function applyHeightFrame(el: HTMLElement, height: number, opacity: number) {
  el.style.display = "";
  el.style.overflow = "hidden";
  el.style.height = `${Math.max(0, height)}px`;
  el.style.opacity = String(Math.max(0, Math.min(1, opacity)));
}

export function finishOpen(el: HTMLElement) {
  el.style.display = "";
  el.style.height = "";
  el.style.overflow = "";
  el.style.opacity = "";
}

export function finishClose(el: HTMLElement) {
  el.style.display = "none";
  el.style.height = "0px";
  el.style.overflow = "hidden";
  el.style.opacity = "0";
}

export function snapCollapsed(el: HTMLElement | null | undefined) {
  if (!el) return;
  finishClose(el);
}

export function snapExpanded(el: HTMLElement | null | undefined) {
  if (!el) return;
  finishOpen(el);
}
