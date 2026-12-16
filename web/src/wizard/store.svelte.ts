import { invoke, installMockInvokeIfNeeded } from "../shared/tauri";

export type WizardStepId =
  | "detect"
  | "brew"
  | "splash"
  | "runtimes"
  | "models"
  | "pi"
  | "done";

export const WIZARD_STEPS: { id: WizardStepId; label: string; optional?: boolean }[] = [
  { id: "detect", label: "环境检测" },
  { id: "brew", label: "Homebrew" },
  { id: "splash", label: "Splash" },
  { id: "runtimes", label: "运行时", optional: true },
  { id: "models", label: "模型目录" },
  { id: "pi", label: "Pi", optional: true },
  { id: "done", label: "完成" },
];

export type BinaryProbe = {
  found?: boolean;
  path?: string | null;
  version?: string | null;
};

export type WizardStatus = {
  wizardCompleted?: boolean;
  shouldAutoOpen?: boolean;
  deps?: {
    splash?: BinaryProbe;
    brew?: BinaryProbe;
    node?: BinaryProbe;
    deno?: BinaryProbe;
    brewInstallUrl?: string;
    brewInstallCmd?: string;
    splashInstallCmd?: string;
    nodeInstallCmd?: string;
    denoInstallCmd?: string;
    platform?: {
      os?: string;
      arch?: string;
      osVersion?: string;
      splashBrewSupported?: boolean;
      splashBrewBlocker?: string | null;
    };
  };
  modelsRoot?: string | null;
  modelsRootSource?: string | null;
  modelsCount?: number;
  modelNames?: string[];
  modelsError?: string | null;
  draftRoot?: string | null;
  pi?: {
    pi?: BinaryProbe;
    modelsPath?: string;
    modelsExists?: boolean;
    splashConfigured?: boolean;
    splashModelCount?: number;
    error?: string | null;
  };
};

export type InstallResult = {
  ok?: boolean;
  message?: string;
  outputTail?: string;
  deps?: WizardStatus["deps"];
};

class WizardStore {
  stepIndex = $state(0);
  status = $state<WizardStatus | null>(null);
  busy = $state(false);
  busyLabel = $state("");
  note = $state("");
  noteError = $state(false);
  installOutput = $state("");
  booted = $state(false);

  get step() {
    return WIZARD_STEPS[this.stepIndex] ?? WIZARD_STEPS[0];
  }

  get deps() {
    return this.status?.deps;
  }

  setNote(msg: string, error = false) {
    this.note = msg;
    this.noteError = error;
  }

  applyStatus(st: WizardStatus) {
    this.status = st;
  }

  async boot() {
    installMockInvokeIfNeeded();
    await this.refresh();
    this.booted = true;
  }

  async refresh() {
    try {
      const st = (await invoke("get_wizard_status")) as WizardStatus;
      this.applyStatus(st);
      this.setNote("已刷新检测结果");
    } catch (err) {
      this.setNote(`检测失败：${err}`, true);
    }
  }

  go(delta: number) {
    const next = Math.max(0, Math.min(WIZARD_STEPS.length - 1, this.stepIndex + delta));
    this.stepIndex = next;
    this.installOutput = "";
    this.setNote("");
  }

  goTo(id: WizardStepId) {
    const idx = WIZARD_STEPS.findIndex((s) => s.id === id);
    if (idx >= 0) this.stepIndex = idx;
    this.installOutput = "";
  }

  async install(packageName: string) {
    if (this.busy) return;
    this.busy = true;
    this.busyLabel = `正在安装 ${packageName}…`;
    this.installOutput = "";
    this.setNote(this.busyLabel);
    try {
      const result = (await invoke("install_dep", { package: packageName })) as InstallResult;
      this.installOutput = result.outputTail || "";
      if (result.deps) {
        this.status = {
          ...(this.status || {}),
          deps: result.deps,
        };
      }
      await this.refresh();
      this.setNote(result.message || (result.ok ? "安装成功" : "安装失败"), !result.ok);
    } catch (err) {
      this.setNote(`安装失败：${err}`, true);
    } finally {
      this.busy = false;
      this.busyLabel = "";
    }
  }

  async pickModels() {
    this.setNote("选择文件夹…");
    try {
      const result = (await invoke("pick_splash_models_dir")) as {
        cancelled?: boolean;
        models_error?: string;
        models_count?: number;
      };
      if (result?.cancelled) {
        this.setNote("已取消");
        return;
      }
      await this.refresh();
      if (result.models_error) {
        this.setNote(result.models_error, true);
        return;
      }
      this.setNote(
        typeof result.models_count === "number"
          ? `已保存模型目录，扫描到 ${result.models_count} 个模型`
          : "已保存模型目录"
      );
    } catch (err) {
      this.setNote(`选择失败：${err}`, true);
    }
  }

  async pickDraft() {
    this.setNote("选择 draft 目录…");
    try {
      const result = (await invoke("pick_splash_draft_dir")) as {
        cancelled?: boolean;
        models_error?: string;
      };
      if (result?.cancelled) {
        this.setNote("已取消");
        return;
      }
      await this.refresh();
      if (result.models_error) this.setNote(result.models_error, true);
      else this.setNote("已保存 draft 目录");
    } catch (err) {
      this.setNote(`选择失败：${err}`, true);
    }
  }

  async configurePi() {
    if (this.busy) return;
    this.busy = true;
    this.setNote("正在配置 Pi…");
    try {
      const result = (await invoke("configure_pi")) as {
        ok?: boolean;
        message?: string;
      };
      await this.refresh();
      this.setNote(result.message || (result.ok ? "Pi 已配置" : "配置失败"), !result.ok);
    } catch (err) {
      this.setNote(`配置失败：${err}`, true);
    } finally {
      this.busy = false;
    }
  }

  async finish(markCompleted = true) {
    try {
      if (markCompleted) {
        const st = (await invoke("set_wizard_completed", { completed: true })) as WizardStatus;
        this.applyStatus(st);
      }
      await invoke("close_wizard_window");
    } catch (err) {
      this.setNote(`关闭失败：${err}`, true);
    }
  }

  async skipOptional() {
    this.go(1);
  }
}

export const wizard = new WizardStore();
