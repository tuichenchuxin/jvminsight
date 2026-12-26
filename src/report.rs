//! 把解析结果渲染成文本。
//!
//! 这一层是**纯函数**：输入 `Dump`，输出字符串，不碰文件、不碰 stdout。
//! 这样输出格式可以被 `tests/report.rs` 精确断言，M3 加 `--json` 时也只是多一个渲染函数。

use crate::dump::Dump;
use serde::Serialize;
use std::collections::BTreeMap;

/// 渲染一份可读的摘要：文件、线程总数、状态分布、死锁环。
///
/// 期望格式（真实 dump 的目标输出）：
///
/// ```text
/// 文件: real-dump.txt
/// 线程总数: 23
/// 状态分布:
///   RUNNABLE       15
///   BLOCKED        2
///   WAITING        3
///   TIMED_WAITING  3
/// 发现 1 个死锁:
///   worker-A -> worker-B -> worker-A
/// ```
///
/// 规则：
/// - 状态按 `state_counts()` 的顺序输出，每行 `"  {:<14} {}"`；
/// - 没有死锁时输出 `未发现死锁`；
/// - 环内**保持等待顺序**：`A -> B` 表示 A 在等 B 持有的锁。排序会破坏这个语义，
///   所以只做"旋转"——把起点换到名字最小的线程，例如 `c -> b -> a -> c` 输出为
///   `a -> c -> b -> a`；最后补一次首元素把环闭合；
/// - 每个环一行、缩进两格；多个环之间按首个名字排序，保证输出稳定。
///
/// 提示：`format!` 往 `String` 里写就够了，最后返回整个字符串（以换行结尾）。
pub fn render_summary(dump: &Dump, source: &str) -> String {
    let mut state = String::new();

    for (i, (s, u)) in dump.state_counts().iter().enumerate() {
        if i != 0 {
            state.push('\n');
        }
        state.push_str(&format!("  {:<15}{}", s.label(), u));
    }

    let mut deadlock_dis = String::new();
    let cycles = dump.deadlock_cycles();
    for v in cycles.iter() {
        let mut first = String::new();
        deadlock_dis.push_str("  ");
        for (i, s) in v.iter().enumerate() {
            if i == 0 {
                first = s.to_string();
            }
            deadlock_dis.push_str(s);
            deadlock_dis.push_str(" -> ");
        }
        deadlock_dis.push_str(first.as_str());
        deadlock_dis.push('\n');
    }
    if !deadlock_dis.is_empty() {
        format!(
            "\
文件: {}
线程总数: {}
状态分布:
{}
发现 {} 个死锁:
{}",
            source,
            dump.threads.len(),
            state,
            cycles.len(),
            deadlock_dis
        )
    } else {
        format!(
            "\
文件: {}
线程总数: {}
状态分布:
{}
未发现死锁\n",
            source,
            dump.threads.len(),
            state
        )
    }
}

pub fn render_summaries(dumps: &[(&Dump, String)]) -> String {
    let mut result = String::new();
    for (i, (dump, source)) in dumps.iter().enumerate() {
        result.push_str(&render_summary(dump, source));
        if i + 1 < dumps.len() {
            result.push('\n');
        }
    }
    result
}

/// 把同一份摘要渲染成 JSON，方便脚本消费（例如 CI 里判断有没有死锁）。
///
/// 约定结构（字段名固定，测试会断言）：
///
/// ```json
/// {
///   "source": "real-dump.txt",
///   "thread_count": 23,
///   "states": { "RUNNABLE": 15, "BLOCKED": 2, "WAITING": 3, "TIMED_WAITING": 3 },
///   "deadlocks": [["worker-A", "worker-B"]],
///   "threads": [
///     { "name": "worker-A", "nid": "0x6603", "state": "BLOCKED", "frames": 3, "locks": 2 }
///   ]
/// }
/// ```
///
/// 注意这里只导出一层"给外部看的视图"，不是直接把内部结构全扔出去：
/// `frames` / `locks` 只给数量，JSON 保持小而稳定；以后要导出完整栈帧，再加字段即可。
///
/// 提示：定义几个 `#[derive(serde::Serialize)]` 的中间结构体，
/// 用 `serde_json::to_string_pretty` 序列化，返回它的 `Result`。
pub fn render_json(dump: &Dump, source: &str) -> Result<String, serde_json::Error> {
    let view = summary_view(dump, source);

    serde_json::to_string_pretty(&view)
}

pub fn render_json_multi(dumps: &[(&Dump, String)]) -> Result<String, serde_json::Error> {
    let views: Vec<JsonView> = dumps
        .iter()
        .map(|(dump, source)| summary_view(dump, source.as_str()))
        .collect();
    serde_json::to_string_pretty(&views)
}

fn summary_view<'a>(dump: &'a Dump, source: &'a str) -> JsonView<'a> {
    let mut states: BTreeMap<&str, usize> = BTreeMap::new();
    for (s, u) in dump.state_counts() {
        states.insert(s.label(), u);
    }
    let threads: Vec<JsonThread> = dump
        .threads
        .iter()
        .map(|t| JsonThread {
            name: &t.name,
            nid: &t.nid,
            state: t.state.label(),
            frames: t.frames.len(),
            locks: t.locks.len(),
        })
        .collect();

    let view = JsonView {
        source,
        thread_count: dump.threads.len(),
        states,
        deadlocks: dump.deadlock_cycles(),
        threads,
    };
    view
}

#[derive(Serialize)]
struct JsonView<'a> {
    source: &'a str,
    thread_count: usize,
    states: BTreeMap<&'a str, usize>,
    deadlocks: Vec<Vec<&'a str>>,
    threads: Vec<JsonThread<'a>>,
}

#[derive(Serialize)]
struct JsonThread<'a> {
    name: &'a str,
    nid: &'a str,
    state: &'a str,
    frames: usize,
    locks: usize,
}
