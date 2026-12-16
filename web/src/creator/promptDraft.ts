/** Local draft for AI create-tool prompt (survives Spotlight hide / restart). */
export const LS_CREATOR_PROMPT_DRAFT = "quickbar.creatorPromptDraft";

export function loadCreatorPromptDraft(): string {
  try {
    const raw = localStorage.getItem(LS_CREATOR_PROMPT_DRAFT);
    if (raw == null) return "";
    return String(raw);
  } catch {
    return "";
  }
}

export function saveCreatorPromptDraft(value: string): void {
  try {
    localStorage.setItem(LS_CREATOR_PROMPT_DRAFT, value);
  } catch {
    /* quota / private mode */
  }
}

export function clearCreatorPromptDraft(): void {
  try {
    localStorage.removeItem(LS_CREATOR_PROMPT_DRAFT);
  } catch {
    /* ignore */
  }
}
