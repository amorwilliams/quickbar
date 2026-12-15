declare global {
  interface Window {
    __TAURI__?: {
      core?: { invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> };
      event?: {
        listen: (
          event: string,
          handler: (event: { payload?: unknown }) => void
        ) => Promise<() => void>;
      };
    };
    __QUICKBAR_MOCK_INVOKE__?: (
      cmd: string,
      args?: Record<string, unknown>,
      real?: Window["__TAURI__"]
    ) => Promise<unknown>;
    __QUICKBAR_MOCK_TOOLS__?: unknown[];
    __QUICKBAR_ON_RESIZE_PANEL__?: (args: { height: number }) => void;
    __QUICKBAR_UI__?: Record<string, unknown>;
  }
}

export function invoke<T = unknown>(
  cmd: string,
  args: Record<string, unknown> = {}
): Promise<T> {
  const api = window.__TAURI__;
  if (!api?.core?.invoke) {
    throw new Error("Tauri API unavailable");
  }
  return api.core.invoke(cmd, args) as Promise<T>;
}

export function listen(
  event: string,
  handler: (event: { payload?: unknown }) => void
): Promise<() => void> {
  const api = window.__TAURI__;
  if (!api?.event?.listen) return Promise.resolve(() => {});
  return api.event.listen(event, handler);
}

/** Install mock invoke wrapper when headless preview sets __QUICKBAR_MOCK_INVOKE__. */
export function installMockInvokeIfNeeded(): void {
  if (typeof window.__QUICKBAR_MOCK_INVOKE__ !== "function") return;
  const real = window.__TAURI__;
  window.__TAURI__ = {
    core: {
      invoke: (cmd, args) => window.__QUICKBAR_MOCK_INVOKE__!(cmd, args, real),
    },
    event: real?.event,
  };
}
