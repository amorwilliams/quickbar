//! In-memory action-level SearchIndex (rebuilt on registry reload).
//! Ranking overlays pin / usage / status at query time — no external index crate.

pub mod pinyin;

use crate::core::prefs::Prefs;
use crate::core::registry::{Tool, ToolAction};
use crate::core::status::{StatusKind, ToolRuntimeStatus};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchKind {
    Exact,
    Prefix,
    Substring,
    Fuzzy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryKind {
    Tool,
    Action,
    Model,
}

#[derive(Debug, Clone)]
struct IndexEntry {
    kind: EntryKind,
    tool_id: String,
    tool_name: String,
    action_id: Option<String>,
    model_id: Option<String>,
    /// Primary display label (action/model/tool name).
    label: String,
    /// Weighted searchable fields: (text_normalized, weight).
    fields: Vec<(String, f32)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub tool_id: String,
    pub tool_name: String,
    pub action_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    pub label: String,
    pub score: f64,
    pub match_kind: MatchKind,
}

#[derive(Debug, Default)]
pub struct SearchIndex {
    entries: Vec<IndexEntry>,
}

impl SearchIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Rebuild from loaded tools. `extra_models` maps tool_id → [(id, label)].
    pub fn rebuild(&mut self, tools: &[Tool], extra_models: &HashMap<String, Vec<(String, String)>>) {
        self.entries.clear();
        for tool in tools {
            self.push_tool(tool);
            for action in &tool.actions {
                if action.id == "start" {
                    continue;
                }
                self.push_action(tool, action);
            }
            for m in &tool.models {
                self.push_model(tool, &m.id, &m.label);
            }
            if let Some(models) = extra_models.get(&tool.id) {
                for (id, label) in models {
                    if tool.models.iter().any(|m| m.id == *id) {
                        continue;
                    }
                    self.push_model(tool, id, label);
                }
            }
        }
    }

    fn push_tool(&mut self, tool: &Tool) {
        let mut fields = Vec::new();
        push_field(&mut fields, &tool.name, 1.0);
        push_field(&mut fields, &tool.id, 0.85);
        if let Some(g) = &tool.group {
            push_field(&mut fields, g, 0.7);
        }
        if let Some(d) = &tool.description {
            push_field(&mut fields, d, 0.7);
        }
        for k in &tool.keywords {
            push_field(&mut fields, k, 0.7);
        }
        for a in &tool.aliases {
            push_field(&mut fields, a, 0.85);
        }
        // Default action target when the tool name itself matches.
        let default_action = tool
            .actions
            .iter()
            .find(|a| a.id != "stop" && a.id != "start")
            .or_else(|| tool.actions.first());
        let (action_id, label) = match default_action {
            Some(a) => (a.id.clone(), a.label.clone()),
            None => return,
        };
        self.entries.push(IndexEntry {
            kind: EntryKind::Tool,
            tool_id: tool.id.clone(),
            tool_name: tool.name.clone(),
            action_id: Some(action_id),
            model_id: None,
            label,
            fields,
        });
    }

    fn push_action(&mut self, tool: &Tool, action: &ToolAction) {
        let mut fields = Vec::new();
        push_field(&mut fields, &action.label, 1.0);
        push_field(&mut fields, &tool.name, 1.0);
        push_field(&mut fields, &action.id, 0.85);
        push_field(&mut fields, &tool.id, 0.85);
        if let Some(d) = &action.description {
            push_field(&mut fields, d, 0.7);
        }
        if let Some(d) = &tool.description {
            push_field(&mut fields, d, 0.55);
        }
        for k in &action.keywords {
            push_field(&mut fields, k, 0.7);
        }
        for k in &tool.keywords {
            push_field(&mut fields, k, 0.55);
        }
        for a in &action.aliases {
            push_field(&mut fields, a, 0.85);
        }
        for a in &tool.aliases {
            push_field(&mut fields, a, 0.7);
        }
        self.entries.push(IndexEntry {
            kind: EntryKind::Action,
            tool_id: tool.id.clone(),
            tool_name: tool.name.clone(),
            action_id: Some(action.id.clone()),
            model_id: action.model.clone(),
            label: action.label.clone(),
            fields,
        });
    }

    fn push_model(&mut self, tool: &Tool, model_id: &str, model_label: &str) {
        let mut fields = Vec::new();
        push_field(&mut fields, model_label, 1.0);
        push_field(&mut fields, model_id, 0.85);
        push_field(&mut fields, &tool.name, 0.7);
        push_field(&mut fields, &tool.id, 0.55);
        let label = if model_label.starts_with('启') {
            model_label.to_string()
        } else {
            format!("启动 {model_label}")
        };
        self.entries.push(IndexEntry {
            kind: EntryKind::Model,
            tool_id: tool.id.clone(),
            tool_name: tool.name.clone(),
            action_id: Some("start".into()),
            model_id: Some(model_id.to_string()),
            label,
            fields,
        });
    }

    pub fn search(
        &self,
        query: &str,
        limit: usize,
        prefs: &Prefs,
        statuses: &HashMap<String, ToolRuntimeStatus>,
    ) -> Vec<SearchHit> {
        let q = normalize(query);
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<SearchHit> = Vec::new();
        for entry in &self.entries {
            let Some((kind, base)) = best_match(&entry.fields, &q) else {
                continue;
            };
            let mut score = base as f64;
            // Overlay dynamic prefs/status (do not rebuild index).
            if prefs.is_pinned(&entry.tool_id) {
                score += 8.0;
            }
            score += prefs.score_for(&entry.tool_id).min(20.0);
            if let Some(st) = statuses.get(&entry.tool_id) {
                score += match st.kind {
                    StatusKind::Running if !st.weights_released => 3.0,
                    StatusKind::Running => 1.5,
                    StatusKind::Stopped => 0.5,
                    _ => 0.0,
                };
            }
            // Prefer concrete actions/models over bare tool rows when tied.
            score += match entry.kind {
                EntryKind::Action => 0.3,
                EntryKind::Model => 0.2,
                EntryKind::Tool => 0.0,
            };
            let action_id = entry.action_id.clone().unwrap_or_default();
            if action_id.is_empty() {
                continue;
            }
            hits.push(SearchHit {
                tool_id: entry.tool_id.clone(),
                tool_name: entry.tool_name.clone(),
                action_id,
                model_id: entry.model_id.clone(),
                label: entry.label.clone(),
                score,
                match_kind: kind,
            });
        }
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.label.cmp(&b.label))
        });
        // Dedupe by (tool, action, model) keeping best score (already sorted).
        let mut seen = std::collections::HashSet::new();
        hits.retain(|h| {
            let key = format!(
                "{}|{}|{}",
                h.tool_id,
                h.action_id,
                h.model_id.as_deref().unwrap_or("")
            );
            seen.insert(key)
        });
        if limit > 0 {
            hits.truncate(limit);
        }
        hits
    }
}

fn push_field(fields: &mut Vec<(String, f32)>, raw: &str, weight: f32) {
    let n = normalize(raw);
    if n.is_empty() {
        return;
    }
    fields.push((n.clone(), weight));
    // Character bigrams for CJK / longer tokens.
    for bg in bigrams(&n) {
        fields.push((bg, weight * 0.5));
    }
    // Pinyin initials + plain syllables (precomputed at rebuild; `pinyin` crate).
    if let Some(py) = pinyin::initials(&n) {
        if py.len() >= 2 {
            fields.push((py, weight * 0.6));
        }
    }
    if let Some(full) = pinyin::plain(&n) {
        if full.len() >= 3 {
            fields.push((full, weight * 0.55));
        }
    }
}

pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if ('\u{4e00}'..='\u{9fff}').contains(&c) {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn bigrams(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.len() < 2 {
        return Vec::new();
    }
    chars.windows(2).map(|w| format!("{}{}", w[0], w[1])).collect()
}

fn best_match(fields: &[(String, f32)], q: &str) -> Option<(MatchKind, f32)> {
    let mut best: Option<(MatchKind, f32)> = None;
    for (field, weight) in fields {
        if let Some((kind, base)) = match_score(field, q) {
            let scored = base * *weight;
            let replace = match best {
                None => true,
                Some((bk, bs)) => {
                    kind_rank(kind) > kind_rank(bk) || (kind == bk && scored > bs)
                }
            };
            if replace {
                best = Some((kind, scored));
            }
        }
    }
    best
}

fn kind_rank(k: MatchKind) -> u8 {
    match k {
        MatchKind::Exact => 4,
        MatchKind::Prefix => 3,
        MatchKind::Substring => 2,
        MatchKind::Fuzzy => 1,
    }
}

fn match_score(hay: &str, q: &str) -> Option<(MatchKind, f32)> {
    if hay.is_empty() || q.is_empty() {
        return None;
    }
    if hay == q {
        return Some((MatchKind::Exact, 100.0));
    }
    // Token-aware prefix: any whitespace-separated token or whole string.
    if hay.starts_with(q) || hay.split_whitespace().any(|t| t.starts_with(q)) {
        return Some((MatchKind::Prefix, 80.0));
    }
    if hay.contains(q) {
        return Some((MatchKind::Substring, 60.0));
    }
    // Subsequence fuzzy.
    let mut it = hay.chars();
    let mut ok = true;
    for qc in q.chars() {
        loop {
            match it.next() {
                Some(hc) if hc == qc => break,
                Some(_) => continue,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            break;
        }
    }
    if ok {
        Some((MatchKind::Fuzzy, 40.0))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::registry::{ScriptRuntime, ToolSource, ToolType};
    use crate::core::status::StatusKind;

    fn tool(id: &str, name: &str, actions: Vec<ToolAction>) -> Tool {
        Tool {
            id: id.into(),
            name: name.into(),
            group: Some("系统".into()),
            icon: None,
            tool_type: ToolType::Script,
            plugin: None,
            port: None,
            binary: None,
            models_root: None,
            draft_root: None,
            models: vec![],
            served_aliases: HashMap::new(),
            actions,
            status: None,
            runtime: Some(ScriptRuntime::Bash),
            entry: Some("./run.sh".into()),
            permissions: None,
            timeout: None,
            description: None,
            keywords: vec![],
            aliases: vec![],
            source: ToolSource::Builtin,
            source_path: None,
        }
    }

    fn action(id: &str, label: &str) -> ToolAction {
        ToolAction {
            id: id.into(),
            label: label.into(),
            command: None,
            path: None,
            url: None,
            app: None,
            model: None,
            args: vec![],
            confirm: false,
            readonly: false,
            timeout: None,
            description: None,
            keywords: vec![],
            aliases: vec![],
        }
    }

    fn index_from(tools: &[Tool]) -> SearchIndex {
        let mut idx = SearchIndex::new();
        idx.rebuild(tools, &HashMap::new());
        idx
    }

    #[test]
    fn exact_and_prefix_and_substring() {
        let tools = vec![tool(
            "system",
            "系统工具",
            vec![action("mute", "静音"), action("unmute", "取消静音")],
        )];
        let idx = index_from(&tools);
        let prefs = Prefs::default();
        let statuses = HashMap::new();

        let exact = idx.search("静音", 10, &prefs, &statuses);
        assert!(!exact.is_empty());
        assert_eq!(exact[0].action_id, "mute");
        assert_eq!(exact[0].match_kind, MatchKind::Exact);

        let sub = idx.search("消静", 10, &prefs, &statuses);
        assert!(sub.iter().any(|h| h.action_id == "unmute"));

        let pref = idx.search("取消", 10, &prefs, &statuses);
        assert!(pref.iter().any(|h| h.action_id == "unmute"));
    }

    #[test]
    fn fuzzy_subsequence() {
        let tools = vec![tool(
            "links",
            "链接",
            vec![action("github", "GitHub")],
        )];
        let idx = index_from(&tools);
        let hits = idx.search("gtb", 10, &Prefs::default(), &HashMap::new());
        assert!(hits.iter().any(|h| h.action_id == "github"));
        assert_eq!(
            hits.iter().find(|h| h.action_id == "github").unwrap().match_kind,
            MatchKind::Fuzzy
        );
    }

    #[test]
    fn keywords_and_aliases() {
        let mut t = tool("sys", "系统", vec![action("mute", "静音")]);
        t.aliases = vec!["system".into()];
        t.keywords = vec!["音量".into()];
        t.actions[0].aliases = vec!["quiet".into()];
        let idx = index_from(&[t]);
        let prefs = Prefs::default();
        let st = HashMap::new();
        assert!(idx.search("system", 5, &prefs, &st).iter().any(|h| h.tool_id == "sys"));
        assert!(idx.search("quiet", 5, &prefs, &st).iter().any(|h| h.action_id == "mute"));
        assert!(idx.search("音量", 5, &prefs, &st).iter().any(|h| h.action_id == "mute"));
    }

    #[test]
    fn pin_and_usage_boost() {
        let tools = vec![
            tool("a", "Alpha", vec![action("run", "Run")]),
            tool("b", "Beta", vec![action("run", "Run")]),
        ];
        let idx = index_from(&tools);
        let mut prefs = Prefs::default();
        prefs.pinned = vec!["b".into()];
        let now = crate::core::audit::now_secs();
        for _ in 0..5 {
            prefs.usage.push(crate::core::prefs::UsageEvent {
                ts: now,
                tool: "b".into(),
                action: "run".into(),
            });
        }
        let hits = idx.search("run", 10, &prefs, &HashMap::new());
        assert_eq!(hits[0].tool_id, "b");
    }

    #[test]
    fn status_boost_running() {
        let tools = vec![
            tool("a", "A", vec![action("go", "Go")]),
            tool("b", "B", vec![action("go", "Go")]),
        ];
        let idx = index_from(&tools);
        let mut statuses = HashMap::new();
        statuses.insert(
            "a".into(),
            ToolRuntimeStatus {
                tool_id: "a".into(),
                kind: StatusKind::Running,
                label: "运行中".into(),
                detail: None,
                model: None,
                weights_released: false,
                extras: None,
            },
        );
        let hits = idx.search("go", 10, &Prefs::default(), &statuses);
        assert_eq!(hits[0].tool_id, "a");
    }

    #[test]
    fn rebuild_replaces_entries() {
        let mut idx = SearchIndex::new();
        idx.rebuild(
            &[tool("a", "A", vec![action("x", "X")])],
            &HashMap::new(),
        );
        let n1 = idx.len();
        idx.rebuild(
            &[tool("b", "B", vec![action("y", "Y")])],
            &HashMap::new(),
        );
        assert!(idx.len() > 0);
        assert_ne!(n1, 0);
        let hits = idx.search("Y", 5, &Prefs::default(), &HashMap::new());
        assert!(hits.iter().all(|h| h.tool_id == "b"));
    }

    #[test]
    fn model_entries_from_extra() {
        let tools = vec![tool("splash", "Splash", vec![action("stop", "停止")])];
        let mut extra = HashMap::new();
        extra.insert(
            "splash".into(),
            vec![("qwen3.8".into(), "Qwen3.8".into())],
        );
        let mut idx = SearchIndex::new();
        idx.rebuild(&tools, &extra);
        let hits = idx.search("qwen", 10, &Prefs::default(), &HashMap::new());
        assert!(hits.iter().any(|h| h.action_id == "start" && h.model_id.as_deref() == Some("qwen3.8")));
    }

    #[test]
    fn normalize_strips_punct() {
        assert_eq!(normalize("Hello, World!"), "hello world");
        assert_eq!(normalize("静音"), "静音");
    }

    #[test]
    fn pinyin_initials_find_custom_chinese_tool() {
        let mut t = tool(
            "bookmarks",
            "常用网址",
            vec![action("bilibili", "打开哔哩哔哩"), action("clean", "清理缓存")],
        );
        t.description = Some("收藏常用站点".into());
        t.keywords = vec!["书签".into()];
        let idx = index_from(&[t]);
        let prefs = Prefs::default();
        let st = HashMap::new();
        // Initials of tool name / action labels.
        assert!(
            idx.search("cywz", 10, &prefs, &st)
                .iter()
                .any(|h| h.tool_id == "bookmarks"),
            "cywz should hit 常用网址"
        );
        assert!(
            idx.search("dkblbl", 10, &prefs, &st)
                .iter()
                .any(|h| h.action_id == "bilibili"),
            "dkblbl should hit 打开哔哩哔哩"
        );
        assert!(
            idx.search("qlhc", 10, &prefs, &st)
                .iter()
                .any(|h| h.action_id == "clean"),
            "qlhc should hit 清理缓存"
        );
        // Full plain pinyin of action label.
        assert!(
            idx.search("qinglihuancun", 10, &prefs, &st)
                .iter()
                .any(|h| h.action_id == "clean"),
            "full pinyin should hit 清理缓存"
        );
    }
}
