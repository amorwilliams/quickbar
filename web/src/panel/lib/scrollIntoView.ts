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
      if (elRect.bottom > parentRect.bottom) {
        parent.scrollTop += elRect.bottom - parentRect.bottom;
      } else if (elRect.top < parentRect.top) {
        parent.scrollTop -= parentRect.top - elRect.top;
      }
      return;
    }
    parent = parent.parentElement;
  }
  el.scrollIntoView({ block: "nearest", inline: "nearest" });
}
