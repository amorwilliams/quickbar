export type ToolStatus = {
  kind?: string;
  label?: string;
  detail?: string;
  model?: string;
  weights_released?: boolean;
};

export type ToolAction = {
  id: string;
  label: string;
  model?: string;
  confirm?: boolean;
  requires_confirm?: boolean;
};

export type ToolModel = {
  id: string;
  label: string;
  model?: string;
  active?: boolean;
};

export type Tool = {
  id: string;
  name: string;
  group?: string | null;
  icon_url?: string | null;
  icon_glyph?: string | null;
  busy?: boolean;
  pinned?: boolean;
  usage_score?: number;
  status?: ToolStatus;
  actions?: ToolAction[];
  models?: ToolModel[];
  models_hint?: string | null;
  log_path?: string | null;
  permissions?: string[];
  dangerous_permissions?: boolean;
  permissions_acked?: boolean;
};

export type ActionTarget = {
  key: string;
  actionId: string;
  model?: string;
  kind: string;
  label: string;
};

export type ActionMatch = {
  toolId: string;
  actionId: string;
  model?: string;
  label: string;
  key: string;
};

export type ToolGroup = {
  name: string;
  tools: Tool[];
};
