const LS_KEY = "quickbar.searchHistory";
const MAX = 40;

export function loadSearchHistory(): string[] {
  try {
    const raw = localStorage.getItem(LS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .map((x) => String(x || "").trim())
      .filter((x) => x.length >= 2)
      .slice(0, MAX);
  } catch {
    return [];
  }
}

export function pushSearchHistory(query: string) {
  const q = query.trim();
  if (q.length < 2) return;
  const prev = loadSearchHistory().filter((x) => x.toLowerCase() !== q.toLowerCase());
  const next = [q, ...prev].slice(0, MAX);
  try {
    localStorage.setItem(LS_KEY, JSON.stringify(next));
  } catch {
    /* ignore quota */
  }
}

/** Record an executed action for prefix ghost completion (label + tool/action). */
export function pushActionHistory(opts: {
  toolId: string;
  actionId: string;
  label?: string;
  model?: string;
}) {
  const label = (opts.label || "").trim();
  if (label.length >= 2) pushSearchHistory(label);
  const path = opts.model
    ? `${opts.toolId}/${opts.actionId}:${opts.model}`
    : `${opts.toolId}/${opts.actionId}`;
  if (path.length >= 2) pushSearchHistory(path);
}

/** Test helper — clear history. */
export function clearSearchHistory() {
  try {
    localStorage.removeItem(LS_KEY);
  } catch {
    /* ignore */
  }
}
