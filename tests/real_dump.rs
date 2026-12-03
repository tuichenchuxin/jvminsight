//! 真实 `jstack` 输出的回归测试（M0.5）。
//!
//! 这份 fixture 是对一个真实 Java 程序跑 `jstack` 得到的完整 dump，和精简版
//! `fixtures/thread-dump.txt` 相比多了三种真实世界的麻烦：
//!
//! 1. **VM 内部线程没有 `#编号`**：`"VM Thread" os_prio=31 ... nid=0x4603 runnable`。
//!    一共 7 个（VM Thread、GC Thread#0、G1 相关），它们也没有 `java.lang.Thread.State` 行。
//! 2. **线程名里带引号**：`"He said "hi"" #16 ...`，jstack 不转义，按"第二个引号"切会截断。
//! 3. **尾部有 deadlock 段落和 Java stack information 段落**，里面会重复出现 `"worker-A":` 这样的行。
//!
//! ## 本文件的约定
//!
//! 没有 `ThreadState` 行的线程，用**头部的状态词**兜底：
//! `runnable` → `Runnable`、`waiting on condition` → `Waiting`、`in Object.wait()` → `Waiting`、
//! `waiting for monitor entry` → `Blocked`。
//! 如果你更想用 `Option<ThreadState>` 表达"缺失"：
//!
//! - `真实dump_带引号的线程名不被截断` 里的状态断言改成 `Some(ThreadState::TimedWaiting)`；
//! - `真实dump_状态分布一致` 里的期望值改成 `Runnable 9 / Waiting 2`，并补一条"7 个线程没有状态"的断言。

use jvminsight::dump::{Dump, ThreadState};

const REAL: &str = include_str!("fixtures/real-dump.txt");

fn parse_real() -> Dump {
    Dump::parse(REAL)
}

#[test]
fn 真实dump_解析出全部23个线程() {
    let dump = parse_real();

    assert_eq!(
        dump.threads.len(),
        23,
        "真实 dump 里有 23 个线程头：16 个 Java 线程 + 7 个没有 #编号 的 VM 内部线程。\
         别把末尾 deadlock / stack information 段落里的 \"worker-A\": 也数进来。"
    );
}

#[test]
fn 真实dump_包含没有编号的_vm_内部线程() {
    let dump = parse_real();
    let names: Vec<&str> = dump.threads.iter().map(|t| t.name.as_str()).collect();

    for expected in [
        "VM Thread",
        "GC Thread#0",
        "G1 Main Marker",
        "G1 Conc#0",
        "G1 Refine#0",
        "G1 Service",
        "VM Periodic Task Thread",
    ] {
        assert!(
            names.contains(&expected),
            "缺少 VM 内部线程 {expected:?}；当前解析出的线程：{names:?}"
        );
    }
}

#[test]
fn 真实dump_带引号的线程名不被截断() {
    let dump = parse_real();
    let thread = dump
        .threads
        .iter()
        .find(|t| t.name.starts_with("He said"))
        .expect("没有找到名字以 `He said` 开头的线程");

    assert_eq!(
        thread.name, r#"He said "hi""#,
        "jstack 不转义线程名里的引号，按\"第二个引号\"切会截断成 `He said `"
    );
    assert_eq!(thread.state, ThreadState::TimedWaiting);
}

#[test]
fn 真实dump_关键线程状态正确() {
    let dump = parse_real();
    let state_of = |name: &str| {
        dump.threads
            .iter()
            .find(|t| t.name == name)
            .map(|t| t.state.clone())
    };

    assert_eq!(state_of("worker-A"), Some(ThreadState::Blocked));
    assert_eq!(state_of("worker-B"), Some(ThreadState::Blocked));
    assert_eq!(state_of("parked-waiter"), Some(ThreadState::Waiting));
    assert_eq!(state_of("main"), Some(ThreadState::TimedWaiting));
    assert_eq!(state_of("Reference Handler"), Some(ThreadState::Runnable));
}

#[test]
fn 真实dump_状态分布一致() {
    let dump = parse_real();
    let counts = dump.state_counts();

    // 16 个 Java 线程有 Thread.State 行：9 RUNNABLE / 2 BLOCKED / 2 WAITING / 3 TIMED_WAITING
    assert_eq!(counts.get(&ThreadState::Blocked), Some(&2));
    // 2 个 Java 线程 + `VM Periodic Task Thread`（头部是 `waiting on condition`）
    assert_eq!(counts.get(&ThreadState::Waiting), Some(&3));
    assert_eq!(counts.get(&ThreadState::TimedWaiting), Some(&3));
    // 9 个 Java 线程 + 6 个头部以 `runnable` 结尾的 VM 线程
    assert_eq!(counts.get(&ThreadState::Runnable), Some(&15));
    assert_eq!(counts.values().sum::<usize>(), 23);
}

#[test]
fn 真实dump_死锁段落不会重复制造线程() {
    let dump = parse_real();
    let names: Vec<&str> = dump.threads.iter().map(|t| t.name.as_str()).collect();

    let count = |want: &str| names.iter().filter(|&&n| n == want).count();
    assert_eq!(
        count("worker-A"),
        1,
        "worker-A 在线程列表、deadlock 段落、Java stack information 段落里各出现一次，\
         但只能产生一个线程"
    );
    assert_eq!(count("worker-B"), 1);
}
