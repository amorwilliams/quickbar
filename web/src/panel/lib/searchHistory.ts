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
