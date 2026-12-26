//! M1 的目标：解析每个线程的栈帧（`at ...`）和锁事件（`- locked ...`）。
//!
//! 目前的实现只填了线程头，所以 `frames` / `locks` 都是空的，这里的断言会红。

use jvminsight::dump::{Dump, Frame, LockEvent, LockKind, Thread};

const REAL: &str = include_str!("fixtures/real-dump.txt");
const SYNTH: &str = include_str!("fixtures/thread-dump.txt");
const REAL_L: &str = include_str!("fixtures/real-dump-l.txt");

fn real() -> Dump {
    Dump::parse(REAL)
}

fn synth() -> Dump {
    Dump::parse(SYNTH)
}

fn thread<'a>(dump: &'a Dump, name: &str) -> &'a Thread {
    dump.threads
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("找不到线程 {name:?}"))
}

#[test]
fn worker_a_的栈帧() {
    let dump = real();
    let frames = &thread(&dump, "worker-A").frames;

    assert_eq!(
        frames.len(),
        3,
        "worker-A 只有 3 个栈帧；如果变成 6 个，说明把末尾 `Java stack information` 段落又追加了一遍"
    );

    assert_eq!(
        frames[0],
        Frame {
            class: "Deadlock".to_string(),
            method: "lambda$main$0".to_string(),
            file: Some("Deadlock.java".to_string()),
            line: Some(6),
        }
    );

    // 类名里有 `$`、地址、斜杠，不能简单按最后一个点切
    assert_eq!(frames[1].class, "Deadlock$$Lambda$1/0x0000009801000a08");
    assert_eq!(frames[1].method, "run");
    assert_eq!(frames[1].file.as_deref(), Some("Unknown Source"));
    assert_eq!(frames[1].line, None, "Unknown Source 没有行号");

    assert_eq!(frames[2].class, "java.lang.Thread");
    assert_eq!(frames[2].method, "run");
    assert_eq!(
        frames[2].file.as_deref(),
        Some("java.base@17.0.11/Thread.java")
    );
    assert_eq!(frames[2].line, Some(840));
}

#[test]
fn worker_a_的锁事件() {
    let dump = real();
    let locks = &thread(&dump, "worker-A").locks;

    assert_eq!(
        locks.as_slice(),
        &[
            LockEvent {
                kind: LockKind::WaitingToLock,
                address: "0x000000070fe1ac80".to_string(),
                class: Some("java.lang.Object".to_string()),
            },
            LockEvent {
                kind: LockKind::Locked,
                address: "0x000000070fe1ac70".to_string(),
                class: Some("java.lang.Object".to_string()),
            },
        ]
    );
}

#[test]
fn parked_waiter_的_waiting_on() {
    let dump = real();
    let locks = &thread(&dump, "parked-waiter").locks;

    assert_eq!(locks.len(), 2, "一个 waiting on + 一个 locked");
    assert_eq!(locks[0].kind, LockKind::WaitingOn);
    assert_eq!(locks[0].address, "0x000000070fe1a428");
    assert_eq!(
        locks[0].class.as_deref(),
        Some("java.lang.Class for Deadlock"),
        "`(a java.lang.Class for Deadlock)` 整段都要保留，不能只取到第一个空格"
    );
    assert_eq!(locks[1].kind, LockKind::Locked);
    assert_eq!(locks[1].address, "0x000000070fe1a428");
}

#[test]
fn parking_to_wait_for_被识别() {
    let dump = synth();
    let locks = &thread(&dump, "main").locks;

    assert_eq!(locks.len(), 1);
    assert_eq!(locks[0].kind, LockKind::ParkingToWait);
    assert_eq!(locks[0].address, "0x0000000400e00010");
    assert_eq!(
        locks[0].class.as_deref(),
        Some("java.util.concurrent.locks.AbstractQueuedSynchronizer$ConditionObject")
    );
}

#[test]
fn native_method_帧没有行号() {
    let dump = real();
    let frames = &thread(&dump, "main").frames;

    assert_eq!(frames.len(), 3);
    assert_eq!(frames[0].class, "java.lang.Thread");
    assert_eq!(frames[0].method, "sleep");
    assert_eq!(
        frames[0].file.as_deref(),
        Some("java.base@17.0.11/Native Method")
    );
    assert_eq!(frames[0].line, None);

    assert_eq!(frames[2].class, "Deadlock");
    assert_eq!(frames[2].method, "main");
    assert_eq!(frames[2].file.as_deref(), Some("Deadlock.java"));
    assert_eq!(frames[2].line, Some(14));
}

#[test]
fn 尾部段落不会重复追加栈帧和锁() {
    let dump = real();
    let worker_a = thread(&dump, "worker-A");

    assert_eq!(worker_a.frames.len(), 3);
    assert_eq!(worker_a.locks.len(), 2);

    // 末尾 "Java stack information" 段落里的 `"worker-A":` 不能变成第二个线程
    assert_eq!(
        dump.threads.iter().filter(|t| t.name == "worker-A").count(),
        1
    );
}

#[test]
fn vm_线程没有栈帧和锁() {
    let dump = real();
    let vm = thread(&dump, "VM Thread");

    assert!(vm.frames.is_empty());
    assert!(vm.locks.is_empty());
}

#[test]
fn 尾部段落不会被挂到最后一个线程上() {
    let dump = real();
    let last = dump.threads.last().expect("至少应当解析出一个线程");

    assert_eq!(last.name, "VM Periodic Task Thread");
    assert!(
        last.frames.is_empty(),
        "`Found one Java-level deadlock` / `Java stack information` 段落里的栈帧被挂到了最后一个线程上：{:?}",
        last.frames
            .iter()
            .map(|f| format!("{}.{}", f.class, f.method))
            .collect::<Vec<_>>()
    );
    assert!(
        last.locks.is_empty(),
        "尾部段落里的锁被挂到了最后一个线程上，共 {} 条：{:?}",
        last.locks.len(),
        last.locks
            .iter()
            .map(|l| format!("{:?} {}", l.kind, l.address))
            .collect::<Vec<_>>()
    );
}

#[test]
fn jstack_l_的_ownable_synchronizer_算_locked() {
    let dump = Dump::parse(REAL_L);
    let holder = thread(&dump, "lock-holder");

    assert!(
        holder.locks.iter().any(|l| {
            l.kind == LockKind::Locked
                && l.address == "0x00000004e4e1abd8"
                && l.class.as_deref()
                    == Some("java.util.concurrent.locks.ReentrantLock$NonfairSync")
        }),
        "`- <0x...> (a ...)` 应当被解析成 Locked，实际：{:?}",
        holder.locks
    );
}

#[test]
fn jstack_l_的_none_不产生锁事件() {
    let dump = Dump::parse(REAL_L);
    let main = thread(&dump, "main");

    assert!(
        main.locks.is_empty(),
        "`- None` 不该产生锁事件，实际：{:?}",
        main.locks
    );
}
