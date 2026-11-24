//! Wire messages exchanged between the host and its peers.
//!
//! These types are serialized to JSON inside encrypted frames. Renaming a
//! variant or field breaks compatibility with older builds, so the shapes stay
//! deliberately small and stable.

use serde::{Deserialize, Serialize};

use crate::ot::Op;

/// Attribution for an edit made by an AI agent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiInfo {
    pub agent: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub effort: String,
    #[serde(default)]
    pub mode: String,
}

impl AiInfo {
    /// A one-line summary such as `Claude Agent · claude-sonnet · high effort`.
    pub fn line(&self) -> String {
        let mut parts = vec![self.agent.clone()];
        if !self.model.is_empty() {
            let short = self.model.rsplit('/').next().unwrap_or(&self.model);
            parts.push(short.to_string());
        }
        if !self.effort.is_empty() && self.effort != "default" {
            parts.push(format!("{} effort", self.effort));
        }
        if !self.mode.is_empty() {
            parts.push(format!("{} mode", self.mode));
        }
        parts.join(" · ")
    }
}

/// A participant in a live session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub github: bool,
    #[serde(default)]
    pub host: bool,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub line: u32,
}

/// Every message the host and peers exchange.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum Msg {
    Hello {
        name: String,
        github: bool,
        build: String,
    },
    Open {
        path: String,
    },
    Edit {
        path: String,
        rev: u64,
        op: Op,
        #[serde(default)]
        ai: Option<AiInfo>,
    },
    Cursor {
        path: String,
        line: u32,
    },
    Welcome {
        you: u64,
        host: String,
        folder: String,
        files: Vec<String>,
        peers: Vec<Peer>,
    },
    Peers {
        peers: Vec<Peer>,
    },
    Snapshot {
        path: String,
        rev: u64,
        text: String,
    },
    Applied {
        path: String,
        rev: u64,
        op: Op,
        author: u64,
        #[serde(default)]
        ai: Option<AiInfo>,
    },
    Ack {
        path: String,
        rev: u64,
    },
    Refused {
        why: String,
    },
    Bye {
        why: String,
    },
}

#[cfg(test)]
mod tests {
    use super::{AiInfo, Msg, Peer};
    use crate::ot::Op;

    fn sample_messages() -> Vec<Msg> {
        vec![
            Msg::Hello {
                name: "Ada".into(),
                github: true,
                build: "1.4.0".into(),
            },
            Msg::Open {
                path: "src/main.rs".into(),
            },
            Msg::Edit {
                path: "src/main.rs".into(),
                rev: 3,
                op: Op::diff("ab", "aXb"),
                ai: Some(AiInfo {
                    agent: "Codex".into(),
                    model: "openai/gpt-x".into(),
                    effort: "high".into(),
                    mode: String::new(),
                }),
            },
            Msg::Cursor {
                path: "src/main.rs".into(),
                line: 7,
            },
            Msg::Welcome {
                you: 4,
                host: "Ada".into(),
                folder: "project".into(),
                files: vec!["src/main.rs".into()],
                peers: vec![Peer {
                    id: 0,
                    name: "Ada".into(),
                    github: false,
                    host: true,
                    file: String::new(),
                    line: 0,
                }],
            },
            Msg::Peers { peers: vec![] },
            Msg::Snapshot {
                path: "src/main.rs".into(),
                rev: 9,
                text: "fn main() {}".into(),
            },
            Msg::Applied {
                path: "src/main.rs".into(),
                rev: 10,
                op: Op::diff("a", "b"),
                author: 2,
                ai: None,
            },
            Msg::Ack {
                path: "src/main.rs".into(),
                rev: 11,
            },
            Msg::Refused {
                why: "slow down".into(),
            },
            Msg::Bye { why: "done".into() },
        ]
    }

    #[test]
    fn messages_survive_json() {
        for msg in sample_messages() {
            let text = serde_json::to_string(&msg).unwrap();
            let back: Msg = serde_json::from_str(&text).unwrap();
            assert_eq!(back, msg);
        }
    }

    #[test]
    fn messages_use_compact_tags() {
        let msg = Msg::Ack {
            path: "a".into(),
            rev: 1,
        };
        let json = serde_json::to_value(&msg).unwrap();
        assert_eq!(json["t"], "Ack");
    }

    #[test]
    fn ai_line_names_agent_model_and_effort() {
        let ai = AiInfo {
            agent: "Claude Agent".into(),
            model: "anthropic/claude-sonnet".into(),
            effort: "high".into(),
            mode: "build".into(),
        };
        assert_eq!(
            ai.line(),
            "Claude Agent · claude-sonnet · high effort · build mode"
        );
        assert_eq!(
            AiInfo {
                agent: "goose".into(),
                effort: "default".into(),
                ..Default::default()
            }
            .line(),
            "goose"
        );
    }

    #[test]
    fn optional_ai_field_defaults_to_none() {
        let text = r#"{"t":"Edit","path":"a","rev":0,"op":{"comps":[]}}"#;
        let msg: Msg = serde_json::from_str(text).unwrap();
        assert!(matches!(msg, Msg::Edit { ai: None, .. }));
    }
}
