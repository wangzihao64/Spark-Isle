use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use serde_json::json;

use crate::agents::qoder::Qoder;
use crate::state::Shared;

const POLL_MS: u64 = 700;
const SCAN_MS: u64 = 2000;

/// 桌面端会话镜像：轮询最新会话 jsonl 的新增行，检出 assistant 回复文本后
/// 发 `session-reply` 事件给前端弹岛。每轮回复（同一 message.id）只有一行非空
/// text，且只在该行完整写出后落盘，因此按行直接上报即是完整回复。
///
/// 岛内 ask 进行期间暂停并跳到文件尾：CLI 续写同一会话，不暂停会把自己的
/// 回复弹回岛上。
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut path: Option<PathBuf> = None;
        let mut offset: u64 = 0;
        let mut scan_at = Instant::now() - Duration::from_secs(SCAN_MS);
        let mut ask_seq_seen: u64 = 0;
        let mut ask_was_active = false;
        loop {
            std::thread::sleep(Duration::from_millis(POLL_MS));
            let state = app.state::<Shared>();
            let (ask_active, ask_seq) = {
                let rt = state.0.lock().unwrap();
                (rt.ask_active, rt.ask_seq)
            };
            // 岛内 ask 期间（含短于一次轮询的 ask）跳过 CLI 写回同一 transcript
            // 的回复；ask 结束后再同步一次末尾，兜住最后一次轮询之后落盘的输出
            if ask_active || ask_was_active || ask_seq != ask_seq_seen {
                ask_seq_seen = ask_seq;
                ask_was_active = ask_active;
                if let Some(p) = &path {
                    if let Ok(meta) = fs::metadata(p) {
                        offset = meta.len();
                    }
                }
                continue;
            }
            if scan_at.elapsed() > Duration::from_millis(SCAN_MS) {
                scan_at = Instant::now();
                let next = Qoder::latest_session_file();
                if next != path {
                    // 首次拾取或切换会话：从当前文件尾开始，不回放历史
                    path = next;
                    offset = path
                        .as_ref()
                        .and_then(|p| fs::metadata(p).ok())
                        .map(|m| m.len())
                        .unwrap_or(0);
                }
            }
            let Some(p) = &path else { continue };
            let Ok(meta) = fs::metadata(p) else { continue };
            if meta.len() <= offset {
                continue;
            }
            let (lines, new_offset) = match read_new_lines(p, offset) {
                Some(v) => v,
                None => continue,
            };
            offset = new_offset;
            for line in lines {
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
                    continue;
                };
                if v.get("type").and_then(|t| t.as_str()) != Some("assistant") {
                    continue;
                }
                let mut text = String::new();
                if let Some(content) = v.get("message").and_then(|m| m.get("content")).and_then(|c| c.as_array()) {
                    for item in content {
                        let is_text = item
                            .get("type")
                            .and_then(|t| t.as_str())
                            .map(|t| t == "text")
                            .unwrap_or(false);
                        if let (true, Some(t)) = (is_text, item.get("text").and_then(|t| t.as_str())) {
                            if !text.is_empty() {
                                text.push('\n');
                            }
                            text.push_str(t);
                        }
                    }
                }
                let text = text.trim();
                if !text.is_empty() {
                    let _ = app.emit("session-reply", json!({ "text": text }));
                }
            }
        }
    });
}

/// 读取 [offset, 最后一个换行符] 之间的完整行；返回 (行文本, 新偏移)。
/// 末尾未写完的半行留给下次轮询。
fn read_new_lines(path: &std::path::Path, offset: u64) -> Option<(Vec<String>, u64)> {
    let mut f = fs::File::open(path).ok()?;
    if f.seek(SeekFrom::Start(offset)).ok()? != offset {
        // 文件被截断重写（会话重建）：从头读
        let _ = f.seek(SeekFrom::Start(0));
    }
    let mut buf = String::new();
    f.read_to_string(&mut buf).ok()?;
    let consumed = buf.rfind('\n').map(|i| i + 1).unwrap_or(0);
    if consumed == 0 {
        return None;
    }
    let lines: Vec<String> = buf[..consumed].lines().map(str::to_string).collect();
    Some((lines, offset + consumed as u64))
}
