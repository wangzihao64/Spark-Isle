use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use tauri::ipc::Channel;

use super::{AgentAdapter, AgentEvent};
use crate::state::Settings;

/// 嵌套 CLI 必须清理的环境变量：这些变量会让 CLI 挂到宿主会话上下文
/// 或进入已废弃的 SDK worker 模式（exit 42 / sdk_worker_removed）。
const ENV_CLEAN: &[&str] = &[
    "QODER_CLI",
    "QODER_SESSION_TYPE",
    "QODER_AGENT_SDK_DAEMON",
    "QODER_AGENT_SDK_WORKER_RUNTIME",
    "QODER_AGENT_SDK_ENTRYPOINT",
    "QODER_AGENT_SDK_VERSION",
    "QODER_SDK_AUTH_PAYLOAD_FILE",
    "QODER_MCP_CLIENT_CAPABILITIES",
    "QODER_CLIENT_VERSION",
    "QODER_WORKER_RUNTIME_ASSET_ROOT",
    "QODER_SEARCH_HOST_PID",
    "QODER_MEMORY_HOST_PID",
];

const SESSION_MAX_AGE_SECS: u64 = 12 * 3600;

pub struct Qoder {
    settings: Settings,
}

struct Session {
    id: String,
    cwd: Option<PathBuf>,
}

impl Qoder {
    pub fn new(settings: Settings) -> Self {
        Self { settings }
    }

    pub fn cli_path() -> Option<PathBuf> {
        let home = std::env::var("HOME").ok()?;
        let p = PathBuf::from(home).join(".qoder/entry/qoder");
        p.exists().then_some(p)
    }

    pub fn available() -> bool {
        Self::cli_path().is_some()
    }

    /// 最近活跃会话（12 小时内）的 transcript 路径，镜像线程也用它
    pub fn latest_session_file() -> Option<PathBuf> {
        let home = std::env::var("HOME").ok()?;
        let root = PathBuf::from(home).join(".qoder/projects");
        let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
        for dir in std::fs::read_dir(root).ok()?.flatten() {
            let sub = dir.path();
            if !sub.is_dir() {
                continue;
            }
            for f in std::fs::read_dir(&sub).ok()?.flatten() {
                let p = f.path();
                if p.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                    continue;
                }
                let Ok(mtime) = std::fs::metadata(&p).and_then(|m| m.modified()) else {
                    continue;
                };
                if best.as_ref().map(|(t, _)| mtime > *t).unwrap_or(true) {
                    best = Some((mtime, p));
                }
            }
        }
        let (mtime, path) = best?;
        let age = std::time::SystemTime::now().duration_since(mtime).ok()?;
        (age.as_secs() <= SESSION_MAX_AGE_SECS).then_some(path)
    }

    /// 最近活跃会话（12 小时内），用于 --resume 续写
    fn latest_session() -> Option<Session> {
        let path = Self::latest_session_file()?;
        let first = std::fs::File::open(&path)
            .ok()
            .and_then(|f| BufReader::new(f).lines().next().transpose().ok())
            .flatten()?;
        let v: serde_json::Value = serde_json::from_str(&first).ok()?;
        let id = v.get("session_id")?.as_str()?.to_string();
        let cwd = v
            .get("cwd")
            .and_then(|c| c.as_str())
            .map(PathBuf::from)
            .filter(|p| p.is_dir());
        Some(Session { id, cwd })
    }
}

impl AgentAdapter for Qoder {
    fn name(&self) -> &'static str {
        "Qoder"
    }

    fn available(&self) -> bool {
        Self::available()
    }

    fn run(&self, prompt: &str, out: &Channel<AgentEvent>) {
        let Some(cli) = Self::cli_path() else {
            let _ = out.send(AgentEvent::Error {
                message: "未找到 Qoder CLI（~/.qoder/entry/qoder）".into(),
            });
            return;
        };
        let session = Self::latest_session();
        let mut cmd = Command::new(&cli);
        cmd.args([
            "-p",
            "--output-format",
            "stream-json",
            "--permission-mode",
            self.settings.permission_mode.as_str(),
        ]);
        if let Some(s) = &session {
            cmd.args(["--resume", &s.id]);
            if let Some(cwd) = &s.cwd {
                cmd.current_dir(cwd);
            }
        }
        for k in ENV_CLEAN {
            cmd.env_remove(k);
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let Ok(mut child) = cmd.spawn() else {
            let _ = out.send(AgentEvent::Error {
                message: "启动 Qoder CLI 失败".into(),
            });
            return;
        };
        let _ = out.send(AgentEvent::Started);
        if let Some(mut stdin) = child.stdin.take() {
            // 写入后关闭 stdin 即提交（argv 传提示词有注入/转义风险）
            let _ = stdin.write_all(prompt.as_bytes());
        }
        let stdout = child.stdout.take().expect("stdout piped");
        let mut done = false;
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            match v.get("type").and_then(|t| t.as_str()) {
                Some("assistant") => {
                    if let Some(content) = v
                        .get("message")
                        .and_then(|m| m.get("content"))
                        .and_then(|c| c.as_array())
                    {
                        for item in content {
                            let is_text = item
                                .get("type")
                                .and_then(|t| t.as_str())
                                .map(|t| t == "text")
                                .unwrap_or(false);
                            if let (true, Some(text)) =
                                (is_text, item.get("text").and_then(|t| t.as_str()))
                            {
                                if !text.is_empty() {
                                    let _ = out.send(AgentEvent::Chunk { text: text.into() });
                                }
                            }
                        }
                    }
                }
                Some("result") => {
                    done = true;
                    let is_err = v
                        .get("is_error")
                        .and_then(|b| b.as_bool())
                        .unwrap_or(false);
                    let subtype = v.get("subtype").and_then(|s| s.as_str()).unwrap_or("");
                    if is_err || subtype.starts_with("error") {
                        let msg = v
                            .get("result")
                            .and_then(|r| r.as_str())
                            .unwrap_or("Qoder 返回错误")
                            .to_string();
                        let _ = out.send(AgentEvent::Error { message: msg });
                    } else {
                        let _ = out.send(AgentEvent::Done);
                    }
                }
                _ => {}
            }
        }
        let _ = child.wait();
        if !done {
            let _ = out.send(AgentEvent::Error {
                message: "Qoder CLI 意外退出".into(),
            });
        }
    }
}
