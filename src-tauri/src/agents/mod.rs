pub mod qoder;

use serde::Serialize;
use tauri::ipc::Channel;

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum AgentEvent {
    Started,
    Chunk { text: String },
    Done,
    Error { message: String },
}

/// Agent 适配层：Qoder 先行，后续新增 Agent 工具只需实现该 trait 并注册。
#[allow(dead_code)] // 扩展点：name/available 供后续多 Agent 注册与能力探测使用
pub trait AgentAdapter: Send + Sync {
    fn name(&self) -> &'static str;
    fn available(&self) -> bool;
    fn run(&self, prompt: &str, out: &Channel<AgentEvent>);
}
