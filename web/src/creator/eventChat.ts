/** Turn CreatorEvent stream into chat-like lines (no raw JSON dumps). */

export type CreatorEventLike = {
  kind: string;
  message?: string;
  line?: string;
  stream?: string;
  name?: string;
  detail?: string;
  path?: string;
  summary?: string;
  ok?: boolean;
};

export type ChatLine = {
  role: "assistant" | "system" | "error";
  text: string;
};

function looksLikeRawJson(s: string): boolean {
  const t = s.trim();
  return (
    (t.startsWith("{") && t.includes('"type"')) ||
    (t.startsWith("{") && t.includes('"delta"')) ||
    (t.startsWith("[") && t.length > 2)
  );
}

function basename(path: string): string {
  const p = path.replace(/\\/g, "/");
  const i = p.lastIndexOf("/");
  return i >= 0 ? p.slice(i + 1) : p;
}

function toolLabel(name: string): string {
  const n = name.toLowerCase();
  if (n === "write" || n === "write_file") return "写入文件";
  if (n === "edit" || n === "apply_patch") return "编辑文件";
  if (n === "read" || n === "read_file") return "读取文件";
  return name;
}

/**
 * Collapse streaming events into a short chat transcript:
 * - assistant text deltas concatenate into one bubble
 * - tool/file/status become compact system lines
 * - raw JSON / empty noise is dropped
 */
export function eventsToChatLines(events: CreatorEventLike[]): ChatLine[] {
  const out: ChatLine[] = [];
  let assistant = "";
  const seenFiles = new Set<string>();
  let lastSystem = "";

  const flushAssistant = () => {
    const t = assistant.trimEnd();
    if (t) out.push({ role: "assistant", text: t });
    assistant = "";
  };

  const pushSystem = (text: string) => {
    const t = text.trim();
    if (!t || t === lastSystem) return;
    flushAssistant();
    out.push({ role: "system", text: t });
    lastSystem = t;
  };

  for (const ev of events || []) {
    switch (ev.kind) {
      case "status": {
        const msg = (ev.message || "").trim();
        if (!msg) break;
        // Skip verbose boot lines that repeat the whole prompt.
        if (msg.startsWith("启动 pi") && msg.includes("prompt=")) {
          pushSystem("开始生成…");
          break;
        }
        if (msg.startsWith("正在调用 ")) {
          pushSystem(msg);
          break;
        }
        pushSystem(msg);
        break;
      }
      case "log": {
        const line = ev.line || "";
        if (!line || looksLikeRawJson(line)) break;
        if (ev.stream === "assistant") {
          assistant += line;
          break;
        }
        if (ev.stream === "stderr") {
          flushAssistant();
          out.push({ role: "error", text: line.trim() });
          break;
        }
        pushSystem(line.trim());
        break;
      }
      case "tool_call": {
        const name = toolLabel(ev.name || "tool");
        pushSystem(`正在${name}…`);
        break;
      }
      case "file_written": {
        const path = (ev.path || "").trim();
        if (!path || path === "prompt.md") break;
        const key = basename(path);
        if (seenFiles.has(key)) break;
        seenFiles.add(key);
        pushSystem(`已写入 ${key}`);
        break;
      }
      case "validation": {
        pushSystem(ev.ok ? "校验通过" : "校验失败");
        break;
      }
      case "done": {
        pushSystem(ev.summary?.trim() || "完成");
        break;
      }
      case "error": {
        flushAssistant();
        const msg = (ev.message || "出错了").trim();
        if (msg) out.push({ role: "error", text: msg });
        break;
      }
      default:
        break;
    }
  }
  flushAssistant();
  return out;
}
