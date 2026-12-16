use crate::core::plugin::runtime;
use crate::core::registry::{StatusSpec, Tool};
use serde::Serialize;
use serde_json::Value;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StatusKind {
    Running,
    Stopped,
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolRuntimeStatus {
    pub tool_id: String,
    pub kind: StatusKind,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Idle release unloaded weights (service still accepts requests).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub weights_released: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extras: Option<Value>,
}

pub fn probe_tool_status(tool: &Tool) -> ToolRuntimeStatus {
    if let Some(status) = runtime().probe_status(tool) {
        return status;
    }

    match &tool.status {
        Some(spec) => probe_spec(tool, spec),
        None => ToolRuntimeStatus {
            tool_id: tool.id.clone(),
            kind: StatusKind::Unknown,
            label: "无状态".into(),
            detail: None,
            model: None,
            weights_released: false,
            extras: None,
        },
    }
}

fn probe_spec(tool: &Tool, spec: &StatusSpec) -> ToolRuntimeStatus {
    match spec.kind.as_str() {
        "splash" => {
            // Owned by the splash plugin; this is only reached if plugin missed.
            ToolRuntimeStatus {
                tool_id: tool.id.clone(),
                kind: StatusKind::Unknown,
                label: "splash 状态需 plugin: splash".into(),
                detail: None,
                model: None,
                weights_released: false,
                extras: None,
            }
        }
        "script" => crate::core::script::probe_status(tool, spec),
        "port" => probe_port(&tool.id, &spec.check),
        "http" => probe_http(&tool.id, &spec.check),
        other => ToolRuntimeStatus {
            tool_id: tool.id.clone(),
            kind: StatusKind::Unknown,
            label: format!("未知探测类型: {other}"),
            detail: None,
            model: None,
            weights_released: false,
            extras: None,
        },
    }
}

fn probe_port(tool_id: &str, check: &str) -> ToolRuntimeStatus {
    if check.starts_with("http://") || check.starts_with("https://") {
        return probe_http(tool_id, check);
    }

    if tcp_reachable(check) {
        ToolRuntimeStatus {
            tool_id: tool_id.into(),
            kind: StatusKind::Running,
            label: "运行中".into(),
            detail: None,
            model: None,
            weights_released: false,
            extras: None,
        }
    } else {
        ToolRuntimeStatus {
            tool_id: tool_id.into(),
            kind: StatusKind::Stopped,
            label: "已停止".into(),
            detail: None,
            model: None,
            weights_released: false,
            extras: None,
        }
    }
}

fn probe_http(tool_id: &str, check: &str) -> ToolRuntimeStatus {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(1))
        .timeout_read(Duration::from_secs(2))
        .build();

    let candidates = http_candidates(check);
    for url in candidates {
        match agent.get(&url).call() {
            Ok(resp) => {
                let detail = if url.contains("/v1/models") {
                    resp.into_string()
                        .ok()
                        .and_then(|body| extract_model_id(&body))
                } else {
                    None
                };
                let model = detail.clone();
                return ToolRuntimeStatus {
                    tool_id: tool_id.into(),
                    kind: StatusKind::Running,
                    label: "运行中".into(),
                    detail,
                    model,
                    weights_released: false,
                    extras: None,
                };
            }
            Err(_) => continue,
        }
    }

    if let Some(hostport) = host_port_from_url(check) {
        if tcp_reachable(&hostport) {
            return ToolRuntimeStatus {
                tool_id: tool_id.into(),
                kind: StatusKind::Running,
                label: "运行中".into(),
                detail: None,
                model: None,
                weights_released: false,
                extras: None,
            };
        }
    }

    ToolRuntimeStatus {
        tool_id: tool_id.into(),
        kind: StatusKind::Stopped,
        label: "已停止".into(),
        detail: None,
        model: None,
        weights_released: false,
        extras: None,
    }
}

fn http_candidates(check: &str) -> Vec<String> {
    let base = check.trim_end_matches('/');
    let mut out = Vec::new();
    if base.ends_with("/v1/models") || base.ends_with("/status") {
        out.push(base.to_string());
    } else {
        out.push(format!("{base}/v1/models"));
        out.push(format!("{base}/status"));
        out.push(base.to_string());
    }
    out
}

fn extract_model_id(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v.get("data")?
        .as_array()?
        .first()?
        .get("id")?
        .as_str()
        .map(|s| s.to_string())
}

fn host_port_from_url(check: &str) -> Option<String> {
    let stripped = check
        .strip_prefix("http://")
        .or_else(|| check.strip_prefix("https://"))?;
    let hostport = stripped.split('/').next()?;
    Some(hostport.to_string())
}

fn tcp_reachable(hostport: &str) -> bool {
    let Ok(addrs) = hostport.to_socket_addrs() else {
        return false;
    };
    for addr in addrs.collect::<Vec<SocketAddr>>() {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok() {
            return true;
        }
    }
    false
}
