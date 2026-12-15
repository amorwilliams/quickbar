import type { ActionMatch, ActionTarget, Tool, ToolGroup } from "../../shared/types";

export const OTHER_GROUP = "其他";
export const LS_TOOL_EXPANDED = "quickbar.toolExpanded";
export const LS_GROUP_COLLAPSED = "quickbar.groupCollapsed";
export const FALLBACK_REFRESH_MS = 45000;

export function loadJsonMap(key: string): Record<string, unknown> {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return {};
    const o = JSON.parse(raw);
    return o && typeof o === "object" && !Array.isArray(o) ? o : {};
  } catch {
    return {};
  }
}

export function saveJsonMap(key: string, map: Record<string, unknown>): void {
  try {
    localStorage.setItem(key, JSON.stringify(map));
  } catch {
    /* ignore */
  }
}

export function toolGroupName(tool: Tool): string {
  const g = String(tool?.group || "").trim();
  return g || OTHER_GROUP;
}

export function groupToolsInOrder(tools: Tool[]): ToolGroup[] {
  const map = new Map<string, Tool[]>();
  const other: Tool[] = [];
  for (const t of tools) {
    const name = toolGroupName(t);
    if (name === OTHER_GROUP) {
      other.push(t);
      continue;
    }
    if (!map.has(name)) map.set(name, []);
    map.get(name)!.push(t);
  }
  const groups = [...map.entries()].map(([name, items]) => ({
    name,
    tools: items,
  }));
  if (other.length) groups.push({ name: OTHER_GROUP, tools: other });
  return groups;
}

export function statusClass(
  kind: string | undefined,
  status?: { weights_released?: boolean } | null
): string {
  if (kind === "pending") return "pending";
  if (kind === "running" && status?.weights_released) return "dormant";
  if (kind === "running") return "running";
  if (kind === "stopped") return "stopped";
  return "unknown";
}

export function progressStatus(
  tool: Tool,
  loadingKey: string | undefined
): { kind: string; text: string; title: string } | null {
  if (!loadingKey) return null;
  if (loadingKey === "stop") {
    return { kind: "pending", text: "停止中…", title: "正在停止 Splash" };
  }
  if (loadingKey === "start" || loadingKey.startsWith("start:")) {
    const wasRunning = tool.status?.kind === "running";
    const target = loadingKey.startsWith("start:")
      ? loadingKey.slice("start:".length)
      : "";
    const text = wasRunning ? "切换中…" : "启动中…";
    const title = target
      ? `${text} → ${target}`
      : wasRunning
        ? "正在切换模型"
        : "正在启动 Splash";
    return { kind: "pending", text, title };
  }
  return { kind: "pending", text: "执行中…", title: "动作执行中" };
}

export function shortStatus(tool: Tool): string {
  const st = tool.status || {};
  if (st.kind === "running") {
    if (st.weights_released) return "已休眠";
    const model = (st.model || "").replace(/^local\//, "");
    if (model) return model;
    if (st.detail) {
      const first = String(st.detail).split("·")[0].trim();
      return first.replace(/^local\//, "") || "运行中";
    }
    return "运行中";
  }
  if (st.kind === "stopped") return "已停止";
  return st.label || "未知";
}

export function statusTooltip(tool: Tool, fallbackText: string): string {
  const st = tool.status || {};
  if (st.weights_released && st.kind === "running") {
    const detail = st.detail ? ` · ${st.detail}` : "";
    return `已休眠 · 权重已释放：默认闲置约 10 分钟后释放内存，下次请求自动恢复${detail}`;
  }
  if (st.detail) return `${st.label || ""} · ${st.detail}`;
  return st.label || fallbackText;
}

export function shortModelLabel(label: string | undefined): string {
  const s = String(label || "");
  const m = s.match(/^([A-Za-z]+\d*(?:\.\d+)?)/);
  if (m) return m[1];
  return s.length > 12 ? `${s.slice(0, 11)}…` : s;
}

export function toolInitial(tool: Tool): string {
  const s = String(tool.name || tool.id || "?").trim();
  return (s[0] || "?").toUpperCase();
}

export function toolNameMatches(tool: Tool, q: string): boolean {
  if (!q) return true;
  const hay = `${tool.id || ""} ${tool.name || ""}`.toLowerCase();
  return hay.includes(q);
}

export function toolMatches(tool: Tool, q: string): boolean {
  if (!q) return true;
  if (toolNameMatches(tool, q)) return true;
  const hay = [
    ...(tool.actions || []).map((a) => a.label),
    ...(tool.actions || []).map((a) => a.id),
    ...(tool.models || []).map((m) => m.label),
    ...(tool.models || []).map((m) => m.id),
  ]
    .join(" ")
    .toLowerCase();
  return hay.includes(q);
}

export function actionTargets(
  tool: Tool,
  isExpanded: (id: string) => boolean,
  { visibleOnly = false }: { visibleOnly?: boolean } = {}
): ActionTarget[] {
  const out: ActionTarget[] = [];
  const expanded = isExpanded(tool.id);
  if (!visibleOnly || expanded) {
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
  }
  if (tool.log_path) {
    out.push({
      key: "log",
      actionId: "log",
      kind: "log",
      label: "日志",
    });
  }
  return out;
}

export function defaultAction(
  tool: Tool
): { actionId: string; model?: string } | null {
  const models = tool.models || [];
  if (models.length) {
    const inactive = models.find((m) => !m.active);
    const pick = inactive || models[0];
    return { actionId: "start", model: pick.id };
  }
  const actions = tool.actions || [];
  const prefer = actions.find((a) => a.id !== "stop") || actions[0];
  if (!prefer) return null;
  return { actionId: prefer.id, model: prefer.model || undefined };
}

export function defaultActionIndex(
  tool: Tool,
  isExpanded: (id: string) => boolean
): number {
  const targets = actionTargets(tool, isExpanded);
  if (!targets.length) return -1;
  const def = defaultAction(tool);
  if (!def) return 0;
  const key = def.model ? `start:${def.model}` : def.actionId;
  const idx = targets.findIndex((t) => t.key === key);
  return idx >= 0 ? idx : 0;
}

export function collectActionMatches(
  tools: Tool[],
  q: string,
  isExpanded: (id: string) => boolean
): ActionMatch[] | null {
  if (!q) return null;
  const hits: ActionMatch[] = [];
  for (const tool of tools) {
    for (const t of actionTargets(tool, isExpanded)) {
      if (t.kind === "log") continue;
      const hay = `${t.label} ${t.actionId} ${t.model || ""}`.toLowerCase();
      if (hay.includes(q)) {
        hits.push({
          toolId: tool.id,
          actionId: t.actionId,
          model: t.model,
          label: t.label,
          key: t.key,
        });
      }
    }
  }
  return hits.length ? hits : null;
}

export function sameIdSet(a: Tool[], b: Tool[]): boolean {
  if (!a || !b || a.length !== b.length) return false;
  const s = new Set(a.map((t) => t.id));
  return b.every((t) => s.has(t.id));
}

export function applySessionOrder(
  tools: Tool[],
  sessionOrder: string[] | null,
  forceReorder: boolean,
  reset = false
): { ordered: Tool[]; sessionOrder: string[]; forceReorder: boolean } {
  if (!tools || !tools.length) {
    return { ordered: tools || [], sessionOrder: [], forceReorder: false };
  }
  if (reset || !sessionOrder || forceReorder) {
    return {
      ordered: tools,
      sessionOrder: tools.map((t) => t.id),
      forceReorder: false,
    };
  }
  const byId = new Map(tools.map((t) => [t.id, t]));
  const ordered: Tool[] = [];
  const nextOrder = [...sessionOrder];
  for (const id of nextOrder) {
    const t = byId.get(id);
    if (t) {
      ordered.push(t);
      byId.delete(id);
    }
  }
  for (const t of tools) {
    if (byId.has(t.id)) {
      ordered.push(t);
      nextOrder.push(t.id);
      byId.delete(t.id);
    }
  }
  return {
    ordered,
    sessionOrder: nextOrder.filter((id) => tools.some((t) => t.id === id)),
    forceReorder: false,
  };
}
