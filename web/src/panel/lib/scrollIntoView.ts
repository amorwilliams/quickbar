const EDGE_PAD = 2;

/** Scroll `el` into its nearest scrollable ancestor's visible area (keyboard nav). */
export function scrollRowIntoView(el: Element | null | undefined): void {
  if (!el || !(el instanceof HTMLElement)) return;
  // Prefer manual scrollTop so overflow:auto list roots move even when the
  // browser would otherwise scroll a non-list ancestor (or no-op).
  let parent: HTMLElement | null = el.parentElement;
  while (parent) {
    const style = getComputedStyle(parent);
    const oy = style.overflowY;
    const scrollable =
      (oy === "auto" || oy === "scroll" || oy === "overlay") &&
      parent.scrollHeight > parent.clientHeight + 1;
    if (scrollable) {
      const parentRect = parent.getBoundingClientRect();
      const elRect = el.getBoundingClientRect();
      // Keep a small pad so border/subpixel rounding still counts as "in view".
      if (elRect.bottom > parentRect.bottom - EDGE_PAD) {
        parent.scrollTop += elRect.bottom - (parentRect.bottom - EDGE_PAD);
      } else if (elRect.top < parentRect.top + EDGE_PAD) {
        parent.scrollTop -= parentRect.top + EDGE_PAD - elRect.top;
      }
      return;
    }
    parent = parent.parentElement;
  }
  el.scrollIntoView({ block: "nearest", inline: "nearest" });
}

/** Whether `el` is fully inside `container` (with EDGE_PAD slack). */
export function isRowInView(container: Element, el: Element): boolean {
  const lr = container.getBoundingClientRect();
  const sr = el.getBoundingClientRect();
  return sr.top >= lr.top - EDGE_PAD && sr.bottom <= lr.bottom + EDGE_PAD;
}
