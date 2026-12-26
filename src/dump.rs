//! thread dump 的数据结构与解析。
//!
//! M0 已完成：线程名、`nid`、线程状态。
//! M1 已完成：栈帧（`at ...`）与锁信息（`- locked ...`）的解析。
//! M2（进行中）：从锁关系里找死锁环。

use std::collections::{BTreeMap, HashMap};

/// 一个线程 dump 的完整内容。
#[derive(Debug, Default)]
pub struct Dump {
    pub threads: Vec<Thread>,
}

/// 单个线程的概要信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread {
    /// 线程名，例如 `worker-1`
    pub name: String,
    /// 操作系统线程号，例如 `0xa305`
    pub nid: String,
    /// 线程状态
    pub state: ThreadState,
    /// 栈帧，按 dump 中出现的顺序
    pub frames: Vec<Frame>,
    /// 锁事件（持有 / 等待），按 dump 中出现的顺序
    pub locks: Vec<LockEvent>,
}

/// 一个栈帧，对应 dump 里的 `at 类名.方法名(文件名:行号)`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// 类名（含包名），例如 `com.example.bank.AccountService`
    pub class: String,
    /// 方法名，例如 `transfer`
    pub method: String,
    /// 文件名；也可能是 `Native Method` 或 `Unknown Source`
    pub file: Option<String>,
    /// 行号；`Native Method` / `Unknown Source` 没有行号
    pub line: Option<u32>,
}

/// 线程块里的一条锁事件，对应 `- locked` / `- waiting to lock` / `- waiting on` / `- parking to wait for`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockEvent {
    pub kind: LockKind,
    /// 对象地址，去掉尖括号，例如 `0x000000070fe1ac80`
    pub address: String,
    /// `(a ...)` 括号里的类型描述，例如 `java.lang.Object`、`java.lang.Class for Deadlock`
    pub class: Option<String>,
}

/// 锁事件的种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LockKind {
    /// `- locked <0x...>`
    Locked,
    /// `- waiting to lock <0x...>`
    WaitingToLock,
    /// `- waiting on <0x...>`：`Object.wait()` 的场景
    WaitingOn,
    /// `- parking to wait for <0x...>`：`LockSupport.park()` 的场景
    ParkingToWait,

    Unknown,
}

impl LockKind {
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        if raw.starts_with("locked") || raw.starts_with("<0x") {
            Some(LockKind::Locked)
        } else if raw.starts_with("waiting to lock") {
            Some(LockKind::WaitingToLock)
        } else if raw.starts_with("waiting on") {
            Some(LockKind::WaitingOn)
        } else if raw.starts_with("parking to wait") {
            Some(LockKind::ParkingToWait)
        } else {
            None
        }
    }
}

/// `java.lang.Thread.State` 的值。
///
/// 多出一个 `Unknown` 兜底：真实 dump 里可能有新版本引入的状态，
/// 解析器不应该因为不认识的取值就失败。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThreadState {
    New,
    Runnable,
    Blocked,
    Waiting,
    TimedWaiting,
    Terminated,
    Unknown(String),
}

impl ThreadState {
    /// 把 dump 里 `Thread.State: ` 之后的内容转成枚举。
    ///
    /// 例如 `BLOCKED (on object monitor)` → `ThreadState::Blocked`。
    ///
    /// 这部分已经写好了，作为"字符串 → 枚举"的参考写法。
    pub fn parse(raw: &str) -> Self {
        let raw = raw.trim();
        if raw.starts_with("NEW") {
            ThreadState::New
        } else if raw.starts_with("RUNNABLE") {
            ThreadState::Runnable
        } else if raw.starts_with("BLOCKED") {
            ThreadState::Blocked
        } else if raw.starts_with("TIMED_WAITING") {
            ThreadState::TimedWaiting
        } else if raw.starts_with("WAITING") {
            ThreadState::Waiting
        } else if raw.starts_with("TERMINATED") {
            ThreadState::Terminated
        } else {
            ThreadState::Unknown(raw.to_string())
        }
    }

    /// 用于输出的规范名称。
    pub fn label(&self) -> &str {
        match self {
            ThreadState::New => "NEW",
            ThreadState::Runnable => "RUNNABLE",
            ThreadState::Blocked => "BLOCKED",
            ThreadState::Waiting => "WAITING",
            ThreadState::TimedWaiting => "TIMED_WAITING",
            ThreadState::Terminated => "TERMINATED",
            ThreadState::Unknown(raw) => raw.as_str(),
        }
    }
}

impl Dump {
    /// 解析整个 dump 文本。
    ///
    /// 线程头的形态：
    ///
    /// ```text
    /// "worker-1" #23 prio=5 os_prio=31 cpu=12.33ms elapsed=3.02s tid=0x0000000202a4d000 nid=0xa305 waiting for monitor entry  [0x000000016f1f9000]
    ///    java.lang.Thread.State: BLOCKED (on object monitor)
    /// ```
    ///
    /// 状态行跟在头部后面，缩进不固定，所以比较时要 `trim`。
    ///
    /// 提示：
    /// - 线程名是头部行第一个 `"` 到第二个 `"` 之间的内容；
    /// - `nid=` 后面到下一个空格之间是 nid；
    /// - 只有"完整头部行"才算新线程（要挡住栈信息段里 `"worker-1":` 这种行）；
    /// - 用 `text.lines()` 逐行处理，用一个 `Option<Thread>` 记住"当前正在解析哪个线程"。
    pub fn parse(text: &str) -> Self {
        let mut threads: Vec<Thread> = Vec::new();
        for line in text.lines() {
            let x = line.trim();
            if x.starts_with("Found one Java-level deadlock") {
                break;
            }
            if x.starts_with("\"") && x.contains("os_prio") {
                let mut name: Option<&str> = None;
                if let Some(rest) = x.strip_prefix('"') {
                    if let Some(end) = rest.find("\" #").or_else(|| rest.find("\" os_prio=")) {
                        name = Some(&rest[..end]);
                    }
                }
                let nid = match x
                    .split_whitespace()
                    .find_map(|tok| tok.strip_prefix("nid="))
                {
                    Some(nid) => nid.to_string(),
                    None => "".to_string(),
                };
                if let Some(name) = name {
                    threads.push(Thread {
                        name: name.to_string(),
                        nid,
                        state: state_from_header(x),
                        frames: Vec::new(),
                        locks: Vec::new(),
                    })
                }
            }
            if let Some(rest) = x.trim().strip_prefix("java.lang.Thread.State:") {
                if let Some(t) = threads.last_mut() {
                    t.state = ThreadState::parse(rest.trim())
                }
            }
            if let Some(frame) = parse_frame(x) {
                if let Some(t) = threads.last_mut() {
                    t.frames.push(frame);
                }
            }
            if let Some(lock_event) = parse_lock(x) {
                if let Some(t) = threads.last_mut() {
                    t.locks.push(lock_event);
                }
            }
        }
        Dump { threads }
    }

    /// 按线程状态计数，用于 CLI 输出。
    ///
    /// 返回值用 `BTreeMap` 是为了让输出顺序稳定（枚举已经派生了 `Ord`）。
    pub fn state_counts(&self) -> BTreeMap<&ThreadState, usize> {
        let mut counts = BTreeMap::new();
        for thread in &self.threads {
            counts
                .entry(&thread.state)
                .and_modify(|curr| *curr += 1)
                .or_insert(1);
        }
        counts
    }

    /// 找出互相等待形成的环（Java monitor 死锁）。
    ///
    /// 每个元素是一个环，按等待关系首尾相接：
    /// `["worker-A", "worker-B"]` 表示 worker-A 在等 worker-B 持有的锁，
    /// worker-B 又在等 worker-A。从哪个线程开始、正序还是逆序都不保证，
    /// 调用方不要依赖环内顺序。
    pub fn deadlock_cycles(&self) -> Vec<Vec<&str>> {
        let n = self.threads.len();

        let mut holder: HashMap<&str, usize> = HashMap::new();
        for (i, thread) in self.threads.iter().enumerate() {
            for lock in &thread.locks {
                if lock.kind == LockKind::Locked {
                    holder.insert(&lock.address, i);
                }
            }
        }

        let mut wait_for: Vec<Option<usize>> = vec![None; n];
        for (i, thread) in self.threads.iter().enumerate() {
            for lock in &thread.locks {
                if lock.kind == LockKind::WaitingToLock {
                    if let Some(&x) = holder.get(&lock.address.as_str()) {
                        wait_for[i] = Some(x);
                    }
                }
            }
        }
        let mut state = vec![0u8; n];
        let mut cycles: Vec<Vec<&str>> = Vec::new();

        for start in 0..n {
            if state[start] != 0 {
                continue;
            }

            let mut path: Vec<usize> = Vec::new();
            let mut idx_path: HashMap<usize, usize> = HashMap::new();
            let mut cur = start;

            while state[cur] == 0 {
                match wait_for[cur] {
                    Some(nx) => {
                        state[cur] = 1;
                        path.push(cur);
                        idx_path.insert(cur, path.len() - 1);
                        cur = nx
                    }
                    None => break,
                }
            }

            if state[cur] == 1 {
                let pos = idx_path[&cur];
                cycles.push(
                    path[pos..]
                        .iter()
                        .map(|&i| self.threads[i].name.as_str())
                        .collect(),
                );
            }
            for i in path {
                state[i] = 2
            }
        }

        for x in &mut cycles {
            if let Some((i, _)) = x.iter().enumerate().min_by_key(|(_, s)| *s) {
                x.rotate_left(i);
            }
        }
        cycles
    }
}

fn state_from_header(line: &str) -> ThreadState {
    if line.trim_end().ends_with("runnable") {
        ThreadState::Runnable
    } else if line.contains("waiting on condition") || line.contains("in Object.wait()") {
        ThreadState::Waiting
    } else if line.contains("waiting for monitor entry") {
        ThreadState::Blocked
    } else if line.contains("sleeping") {
        ThreadState::TimedWaiting
    } else {
        ThreadState::Unknown("MISSING".into())
    }
}

fn parse_frame(line: &str) -> Option<Frame> {
    let rest = line.trim().strip_prefix("at ")?;

    // 最后一个 '(' 到第一个 ')' 之间是 file:line 部分
    let open = rest.rfind('(')?;
    let close = rest[open + 1..].find(')')? + open + 1;

    let qualified = rest[..open].trim();
    let inside = &rest[open + 1..close];

    // 最后一个 '.' 分界：前 = 类，后 = 方法
    let dot = qualified.rfind('.')?;
    let class: &str = &qualified[..dot];
    let method = &qualified[dot + 1..];

    // 解析 file:line
    let (file, line_no) = match inside.rfind(':') {
        Some(c) => {
            let f = inside[..c].trim();
            let l = inside[c + 1..].trim().parse::<u32>().ok();
            (
                if f.is_empty() {
                    None
                } else {
                    Some(f.to_string())
                },
                l,
            )
        }
        None => (Some(inside.to_string()), None),
    };

    Some(Frame {
        class: class.to_string(),
        method: method.to_string(),
        file,
        line: line_no,
    })
}

fn parse_lock(line: &str) -> Option<LockEvent> {
    let rest = line.trim().strip_prefix("- ")?;
    let add_s = rest.find('<')?;
    let add_st = rest.find('>')?;
    let lock_kind = LockKind::parse(rest.trim())?;
    let lp_s = rest.rfind("(a ");
    let lp_st = rest.rfind(")");
    let mut class = None;
    if let Some(s) = lp_s {
        if let Some(st) = lp_st {
            class = Some(rest[s + 3..st].to_string());
        }
    }
    Some(LockEvent {
        kind: lock_kind,
        address: rest[add_s + 1..add_st].to_string(),
        class,
    })
}
