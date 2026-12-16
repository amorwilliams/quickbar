import type { ActionMatch, Tool } from "../../shared/types";

const EXACT = 100;
const PREFIX = 80;
const SUBSTR = 60;
const FUZZY = 40;

export function matchScore(hay: string, q: string): number {
  if (!q) return 0;
  const h = hay.toLowerCase();
  const needle = q.toLowerCase();
  if (h === needle) return EXACT;
  if (h.startsWith(needle)) return PREFIX;
  if (h.includes(needle)) return SUBSTR;
  let i = 0;
  for (const ch of h) {
    if (ch === needle[i]) i += 1;
    if (i >= needle.length) return FUZZY;
  }
  return 0;
}

export function bestFieldScore(fields: string[], q: string): number {
  let best = 0;
  for (const f of fields) {
    const s = matchScore(f, q);
    if (s > best) best = s;
  }
  return best;
}

/** Heuristic: longer / spaced / CJK phrases → treat as create intent. */
export function looksLikeNaturalLanguage(q: string): boolean {
  const s = q.trim();
  if (!s) return false;
  if (/\s/.test(s)) return true;
  if (/[\u4e00-\u9fff]/.test(s) && s.length >= 4) return true;
  if (s.length >= 12) return true;
  if (/^(帮|请|做|写|创建|生成|做一个|帮我)/.test(s)) return true;
  return false;
}

export function shouldShowAiCreate(q: string, hitCount: number): boolean {
  const s = q.trim();
  if (!s) return false;
  if (hitCount === 0) return true;
  return looksLikeNaturalLanguage(s);
}

function statusRank(tool: Tool): number {
  const k = tool.status?.kind;
  if (k === "running" && !tool.status?.weights_released) return 3;
  if (k === "running") return 2;
  if (k === "stopped") return 1;
  return 0;
}

function statusKindOf(tool: Tool): string {
  const kind = tool.status?.kind;
  if (kind === "pending") return "pending";
  if (kind === "running" && tool.status?.weights_released) return "dormant";
  if (kind === "running") return "running";
  if (kind === "stopped") return "stopped";
  return "unknown";
}

function shortStatusOf(tool: Tool): string {
  const st = tool.status || {};
  if (st.kind === "running") {
    if (st.weights_released) return "已休眠";
    const model = (st.model || "").replace(/^local\//, "");
    if (model) return model;
    return "运行中";
  }
  if (st.kind === "stopped") return "已停止";
  return st.label || "未知";
}

type RankTarget = {
  key: string;
  actionId: string;
  model?: string;
  kind: string;
  label: string;
};

function allActionTargets(tool: Tool): RankTarget[] {
  const out: RankTarget[] = [];
  for (const m of tool.models || []) {
    out.push({
      key: `start:${m.id}`,
      actionId: "start",
      model: m.id,
      kind: "model",
      label: m.label || m.id,
    });
  }
  for (const a of tool.actions || []) {
    if (a.id === "start") continue;
    out.push({
      key: a.id,
      actionId: a.id,
      model: a.model || undefined,
      kind: "action",
      label: a.label || a.id,
    });
  }
  return out;
}

export function rankActionMatches(tools: Tool[], qRaw: string): ActionMatch[] {
  const q = qRaw.trim().toLowerCase();
  if (!q) return [];
  const hits: ActionMatch[] = [];
  for (const tool of tools) {
    const toolScore = bestFieldScore(
      [tool.id || "", tool.name || "", tool.group || ""],
      q
    );
    for (const t of allActionTargets(tool)) {
      const actionScore = bestFieldScore(
        [t.label || "", t.actionId || "", t.model || "", tool.id || "", tool.name || ""],
        q
      );
      const score = Math.max(toolScore, actionScore);
      if (score <= 0) continue;
      const label =
        t.kind === "model"
          ? t.label?.startsWith("启动")
            ? t.label
            : `启动 ${t.label || t.model || t.actionId}`
          : t.label || t.actionId;
      hits.push({
        toolId: tool.id,
        toolName: tool.name || tool.id,
        iconUrl: tool.icon_url || null,
        iconGlyph: tool.icon_glyph || null,
        actionId: t.actionId,
        model: t.model,
        label,
        key: t.key,
        kind: t.kind,
        score,
        pinned: !!tool.pinned,
        usageScore: Number(tool.usage_score) || 0,
        statusKind: statusKindOf(tool),
        statusText: shortStatusOf(tool),
      });
    }
  }
  hits.sort((a, b) => {
    if (b.score !== a.score) return b.score - a.score;
    if (Number(b.pinned) !== Number(a.pinned)) return Number(b.pinned) - Number(a.pinned);
    if ((b.usageScore || 0) !== (a.usageScore || 0)) {
      return (b.usageScore || 0) - (a.usageScore || 0);
    }
    const toolA = tools.find((t) => t.id === a.toolId);
    const toolB = tools.find((t) => t.id === b.toolId);
    const sr = statusRank(toolB || ({} as Tool)) - statusRank(toolA || ({} as Tool));
    if (sr) return sr;
    return a.label.localeCompare(b.label, "zh");
  });
  return hits;
}

/** Back-compat wrapper used by panel store syncSearchMode. */
export function collectActionMatches(
  tools: Tool[],
  q: string,
  _isExpanded: (id: string) => boolean
): ActionMatch[] | null {
  const hits = rankActionMatches(tools, q);
  return hits.length ? hits : null;
}
