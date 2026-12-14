use crate::core::registry::{StatusSpec, Tool};
use serde::Serialize;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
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
}

pub fn probe_tool_status(tool: &Tool) -> ToolRuntimeStatus {
    match &tool.status {
        Some(spec) => probe_spec(&tool.id, spec),
        None => ToolRuntimeStatus {
            tool_id: tool.id.clone(),
            kind: StatusKind::Unknown,
            label: "无状态".into(),
            detail: None,
        },
    }
}

fn probe_spec(tool_id: &str, spec: &StatusSpec) -> ToolRuntimeStatus {
    match spec.kind.as_str() {
        "port" => probe_port(tool_id, &spec.check),
        "http" => probe_http(tool_id, &spec.check),
        other => ToolRuntimeStatus {
            tool_id: tool_id.into(),
            kind: StatusKind::Unknown,
            label: format!("未知探测类型: {other}"),
            detail: None,
        },
    }
}

fn probe_port(tool_id: &str, check: &str) -> ToolRuntimeStatus {
    // Accept either host:port or http(s)://host:port[/...]
    if check.starts_with("http://") || check.starts_with("https://") {
        return probe_http(tool_id, check);
    }

    let reachable = tcp_reachable(check);
    if reachable {
        ToolRuntimeStatus {
            tool_id: tool_id.into(),
            kind: StatusKind::Running,
            label: "运行中".into(),
            detail: None,
        }
    } else {
        ToolRuntimeStatus {
            tool_id: tool_id.into(),
            kind: StatusKind::Stopped,
            label: "已停止".into(),
            detail: None,
        }
    }
}

fn probe_http(tool_id: &str, check: &str) -> ToolRuntimeStatus {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(1))
        .timeout_read(Duration::from_secs(2))
        .build();

    // Prefer /v1/models for Splash-like services when base URL given.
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
                return ToolRuntimeStatus {
                    tool_id: tool_id.into(),
                    kind: StatusKind::Running,
                    label: "运行中".into(),
                    detail,
                };
            }
            Err(_) => continue,
        }
    }

    // Fall back to TCP on host:port if HTTP failed.
    if let Some(hostport) = host_port_from_url(check) {
        if tcp_reachable(&hostport) {
            return ToolRuntimeStatus {
                tool_id: tool_id.into(),
                kind: StatusKind::Running,
                label: "运行中".into(),
                detail: None,
            };
        }
    }

    ToolRuntimeStatus {
        tool_id: tool_id.into(),
        kind: StatusKind::Stopped,
        label: "已停止".into(),
        detail: None,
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
    // Minimal parse without requiring url crate for all cases.
    let stripped = check
        .strip_prefix("http://")
        .or_else(|| check.strip_prefix("https://"))?;
    let hostport = stripped.split('/').next()?;
    Some(hostport.to_string())
}

fn tcp_reachable(hostport: &str) -> bool {
    let addrs = match hostport.to_socket_addrs() {
        Ok(a) => a.collect::<Vec<SocketAddr>>(),
        Err(_) => {
            // If only a port-like URL path failed earlier; try as-is with localhost
            return false;
        }
    };
    for addr in addrs {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok() {
            return true;
        }
    }
    false
}
