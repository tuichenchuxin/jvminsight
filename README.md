# jvminsight

[![crates.io](https://img.shields.io/crates/v/jvminsight.svg)](https://crates.io/crates/jvminsight)
[![docs.rs](https://docs.rs/jvminsight/badge.svg)](https://docs.rs/jvminsight)
[![CI](https://github.com/tuichenchuxin/jvminsight/actions/workflows/ci.yml/badge.svg)](https://github.com/tuichenchuxin/jvminsight/actions/workflows/ci.yml)

解析 `jstack` 导出的 thread dump：统计线程状态、汇总栈帧与锁、检测 monitor 死锁。
支持文本 / JSON 输出，可以一次并行分析多个文件。

## 安装

```bash
cargo install jvminsight            # 从 crates.io 安装
cargo install --path .              # 或者从源码安装
```

## 用法

```bash
jstack <pid> > dump.txt
jvminsight dump.txt                 # 文本摘要
jvminsight --json dump.txt          # 单文件：JSON 对象
jvminsight --json a.txt b.txt       # 多文件：JSON 数组，顺序与输入一致
jvminsight a.txt b.txt c.txt        # 并行分析多个文件
jvminsight --fail-on-deadlock dump.txt   # 检测到死锁时退出码 2
```

示例输出：

```text
文件: dump.txt
线程总数: 23
状态分布:
  RUNNABLE       15
  BLOCKED        2
  WAITING        3
  TIMED_WAITING  3
发现 1 个死锁:
  worker-A -> worker-B -> worker-A
```

退出码：

| 退出码 | 含义 |
| --- | --- |
| `0` | 成功（没有启用 `--fail-on-deadlock` 时，发现死锁也是 0） |
| `1` | 有文件读取或解析失败，stderr 会说明是哪个文件、为什么 |
| `2` | 启用了 `--fail-on-deadlock` 且检测到死锁 |

## 功能与限制

- 解析 Java 线程和 VM 内部线程（包括没有 `#编号` 的 GC / VM 线程）
- 解析栈帧和 `locked` / `waiting to lock` / `waiting on` / `parking to wait for`
- 解析 `jstack -l` 的 ownable synchronizers（`ReentrantLock` 等持有的同步器，归类为 `locked`）
- 检测 monitor（`synchronized`）死锁环；`Object.wait()` 和 AQS parking 不算死锁边
- 已知限制：线程名里带引号时用 `" #` / `" os_prio=` 定界，极端命名可能误判

## 开发日志（从 M0 到发布）

### 第一个任务（M0）：让 4 个测试变绿

```bash
cd jvminsight
cargo test          # 现在应该 4 个失败，都是 todo!() 的 panic
```

要填的是 [src/dump.rs](src/dump.rs) 里的两个函数：

- `Dump::parse`：从 dump 文本里抽出线程名、nid、状态；
- `Dump::state_counts`：按状态计数。

填完跑通以后，命令行也应该能用了：

```bash
cargo run -- tests/fixtures/thread-dump.txt
```

预期输出类似：

```text
文件: tests/fixtures/thread-dump.txt
线程总数: 5
状态分布:
  RUNNABLE       1
  BLOCKED        2
  WAITING        1
  TIMED_WAITING  1
```

（顺序由 `ThreadState` 枚举的声明顺序决定，因为 `BTreeMap` 用的就是这个 `Ord`。
想让输出按字母序，就按 `label()` 排一遍。）

### 一个坑：样本里混了别的段落

`tests/fixtures/thread-dump.txt` 是完整 dump，除了线程列表，末尾还有两段：

```text
Found one Java-level deadlock:
=============================
"worker-1":
  waiting to lock monitor 0x... (object 0x..., a com.example.bank.Account),
  which is held by "worker-2"

Java stack information for the threads listed above:
===================================================
"worker-1":
	at com.example.bank.AccountService.transfer(AccountService.java:54)
```

注意后面那段里又出现了 `"worker-1":` 这样的行——**它是栈信息，不是线程头**。
你的解析如果只看"行首是不是引号"，就会把线程数数成 8 个。真正可靠的判据是完整头部模式
（带 `#编号`、`prio=`、`tid=`、`nid=` 的那一行）。这是真实 dump 就有的坑，也是这个项目第一个真正的设计题。

### M0.5：真实 dump 回归测试

`tests/fixtures/real-dump.txt` 是一份**真正的 `jstack` 输出**（一个故意写成死锁的 Java 程序），
比精简样本多了三种真实情况：

```bash
cargo test --test real_dump
```

当前应当是 4 红 2 绿。要满足的目标：

1. **23 个线程全部解析出来**——其中 7 个 VM 内部线程没有 `#编号`（`"VM Thread" os_prio=31 ...`），
   头部判据不能依赖 `" #"`；
2. **线程名 `He said "hi"` 不被截断**——jstack 不转义引号，所以要找结束定界符 `" #` 或 `" os_prio=`，
   而不是"第二个引号"；
3. **没有 `Thread.State` 行的 VM 线程要有状态**——用头部的状态词兜底：
   `runnable` → `Runnable`、`waiting on condition` / `in Object.wait()` → `Waiting`、
   `waiting for monitor entry` → `Blocked`。
   注意 7 个 VM 线程里有 6 个以 `runnable` 结尾，但 `VM Periodic Task Thread` 是 `waiting on condition`，
   所以最终分布是 **RUNNABLE 15 / BLOCKED 2 / WAITING 3 / TIMED_WAITING 3**。
   也可以把 `state` 改成 `Option<ThreadState>` 来显式表达"缺失"（测试文件顶部写了怎么改断言）。

顺带一提，这份 dump 末尾已经带了 `Found one Java-level deadlock` 段落，M2 做死锁检测时可以直接用。

### M1：解析栈帧与锁信息

数据模型已经加好（`Frame`、`LockEvent`、`LockKind`），`parse` 里只留了 `Vec::new()` 占位。

```bash
cargo test --test frames_locks
```

要走通这 7 个测试，需要把线程块里的两类行接进来：

```text
	at Deadlock.lambda$main$0(Deadlock.java:6)
	- waiting to lock <0x000000070fe1ac80> (a java.lang.Object)
	- locked <0x000000070fe1ac70> (a java.lang.Object)
	- waiting on <0x000000070fe1a428> (a java.lang.Class for Deadlock)
	- parking to wait for  <0x0000000400e00010> (a java.util.concurrent.locks...ConditionObject)
```

四个坑：

1. `(Unknown Source)`、`(Native Method)` **没有行号**；
2. 末尾的 `Java stack information` 段落会把 `worker-A` / `worker-B` 的栈帧和锁**再抄一遍**，
   在 `Found one Java-level deadlock:` 处停止解析最省事；
   注意：如果不停止，这些行不会挂在 `worker-A` 上，而是会**静默挂到列表最后一个线程**
   （真实 dump 里是 `VM Periodic Task Thread`）。测试 `尾部段落不会被挂到最后一个线程上` 专门抓这个。
3. `parking to wait for` 后面是**两个空格**，别按单空格切；
4. 类名里有 `$`、`/`、地址（`Deadlock$$Lambda$1/0x...`），按"最后一个 `.`"分 class/method 才稳。

`jstack -l` 还会在线程块末尾打印 `Locked ownable synchronizers:`，里面是：

```text
	- <0x000000070fe1aae8> (a java.util.concurrent.locks.ReentrantLock$NonfairSync)
```

这种行没有 `locked` 前缀，但现在会被解析成 `LockKind::Unknown` 塞进 `locks`。
要么映射成 `Locked`，要么让 `parse_lock` 直接跳过 `Unknown` ——留给 M1.5 决定。

一个留给后面的设计题：现在 `Frame` 自带 `String`，每帧都分配一次。改成 `Frame<'a> { class: &'a str, ... }`
可以零拷贝，但 `Dump` 会带上生命周期参数，还会撞上自引用结构的问题——这正是原书第 1 章"借用 vs 拥有"的现实版本。
先用拥有所有权的版本跑通，M4 再评估要不要改。

### M2：死锁检测

`Dump::deadlock_cycles()` 已经留好签名，返回每个环里的线程名。

```bash
cargo test --test deadlock
```

思路：

1. 建 `地址 -> 当前持有者` 表，**只有 `LockKind::Locked` 算持有**；
2. 建等待边 `线程 -> 它等着的那个持有者`，**只有 `LockKind::WaitingToLock` 算 monitor 等待**；
   `WaitingOn`（`Object.wait()` 会释放 monitor）和 `ParkingToWait`（等的是 AQS 条件队列）都不是死锁边；
3. 顺着边走，走回已经到过的线程就是环；多个起点会找到同一个环，需要去重
   （简单做法：把环旋转到最小下标开头，再放进 `HashSet`）。

真实 dump 的预期：恰好一个环，包含 `worker-A` 和 `worker-B`；
合成样本的预期：恰好一个环，包含 `worker-1` 和 `worker-2`，`main` 的 parking 不参与。

### M2.5：CLI 输出

CLI 现在拆成三段，只有第一段碰 IO：

```text
main.rs      读文件、取参数        ← 唯一的 IO
dump.rs      Dump::parse           ← 纯函数
report.rs    render_summary        ← 纯函数，输出可被精确断言
```

```bash
cargo test --test report                  # 现在 3 红
cargo run -- tests/fixtures/real-dump.txt # 实现后应打印完整摘要
```

目标输出：

```text
文件: tests/fixtures/real-dump.txt
线程总数: 23
状态分布:
  RUNNABLE       15
  BLOCKED        2
  WAITING        3
  TIMED_WAITING  3
发现 1 个死锁:
  worker-A -> worker-B -> worker-A
```

写法提示：

- 用 `format!` + `push_str` 往一个 `String` 里拼，最后整体返回；
- 状态行是 `format!("  {:<14} {}\n", state.label(), count)`；
- 环内**不要排序**：`A -> B` 表示 A 等 B，排序会把 3 个以上线程的环改成语义错误的顺序。
  正确做法是只旋转起点到名字最小的线程（`rotate_left(min_pos)`），末尾补一次首名字闭合；
- 每个环一行、缩进两格，多个环按首个名字排序；
- 没有环时输出 `未发现死锁`。

为什么不在 `main.rs` 里直接 `println!`：输出逻辑一旦和 stdout 绑在一起，测试就得重定向捕获；
抽成纯函数后 `assert_eq!` 直接比对整段文本，M3 的 `--json` 也只是再加一个 `render_json`。

### M3：JSON 输出

`--json` 参数和 `report::render_json` 已经接好，测试在 `tests/json.rs`。

```bash
cargo test --offline --test json               # 现在 3 红
cargo run --offline -- --json tests/fixtures/real-dump.txt
```

目标结构：

```json
{
  "source": "real-dump.txt",
  "thread_count": 23,
  "states": { "BLOCKED": 2, "RUNNABLE": 15, "TIMED_WAITING": 3, "WAITING": 3 },
  "deadlocks": [["worker-A", "worker-B"]],
  "threads": [
    { "name": "worker-A", "nid": "0x6603", "state": "BLOCKED", "frames": 3, "locks": 2 }
  ]
}
```

技巧：

- 不要在领域类型上直接 `derive(Serialize)`：`ThreadState::Unknown(String)` 会变成
  `{"Unknown": "..."}` 这种带标签的对象，外部消费者很难用。
- 在 `report` 里定义一层"给外部看的视图"结构体，字段用 `&str` 借用：
  `name: &'a str`、`state: &'a str`，序列化时不复制字符串。
- `state_counts()` 转成 `BTreeMap<String, usize>`，key 用 `state.label()`，输出顺序天然稳定。
- 最后 `serde_json::to_string_pretty(&view)`，直接返回它的 `Result`。

> 网络提示：本机 cargo 缓存里已经有 `serde 1.0.229` / `serde_json 1.0.154`，
> 如果 `cargo test` 拉取 crates.io 失败，用 `cargo test --offline` 即可。

### M3.5：错误处理分层

`src/loader.rs` 里的错误类型和 `Display` / `Error` 已经写好，只留 `load` 待实现。

```bash
cargo test --offline --test loader    # 现在 5 红
```

三层各管什么：

| 层 | 类型 | 特点 |
| --- | --- | --- |
| `loader` | 手写枚举 `LoadError` | 可 `match`；`source()` 把 IO 错误挂成 "Caused by" |
| `report` | `serde_json::Error` | 直接透传，不额外包装 |
| `main` | `anyhow::Error` | 负责上下文和漂亮的最终输出 |

目标行为：

```text
$ cargo run -- 不存在.txt
Error: 读取 不存在.txt 失败

Caused by:
    No such file or directory (os error 2)

$ cargo run -- 不是dump.txt
Error: 不是dump.txt 里没有解析到任何线程，可能不是 JVM thread dump
```

为什么先手写再上 `thiserror`：`thiserror` 的 `#[error("...")]` / `#[source]` 生成的就是
你已经写好的那些 `Display` / `Error` 实现。先看明白 `source()` 怎么让 `anyhow` 打印出
"Caused by"，之后换成 `thiserror` 只是删掉样板代码。

### M4：并行分析多个文件

`src/batch.rs` 已经留好 `FileResult` 和 `analyze`，`main` 也改成接收多个文件。

```bash
cargo test --offline --test batch    # 现在 4 红（1 个 Send/Sync 断言已绿）
cargo run --offline -- tests/fixtures/real-dump.txt tests/fixtures/thread-dump.txt
```

为什么用 `std::thread::scope` 而不是 `thread::spawn`：

```rust
// spawn：闭包必须 'static，只能把 PathBuf clone 进线程
std::thread::spawn(move || ...);

// scope：可以借用外部的 &[PathBuf]，作用域结束自动 join
std::thread::scope(|s| {
    let handles: Vec<_> = paths.iter().map(|p| s.spawn(move || ...)).collect();
    // 按 handles 的顺序 join，结果顺序就和输入一致
});
```

三个要点：

1. **能编译就说明是线程安全的**：`Dump` 的字段都是 `String` / `Vec` / 枚举，自动实现 `Send`；
   测试 `dump_是_send_sync` 做了编译期断言，将来谁加了 `Rc` 会立刻编译失败。
2. **顺序**：`spawn` 出去的 handle 按输入顺序收集，再按顺序 `join`，`Vec` 的顺序自然稳定。
3. **失败隔离**：每个文件返回自己的 `Result`，一个文件坏了不影响其它文件；
   `main` 收集失败数量，最后用非零退出码报告。

后续可玩：等网络方便时把 `analyze` 换成 `rayon` 的
`paths.par_iter().map(...).collect::<Vec<_>>()`，`collect` 同样保序，可以对比两种写法。

### 里程碑

每个里程碑都刻意让一个 Rust 难点自然出现，而不是为了学它而学它。

| 里程碑 | 做什么 | 顺带吃透 |
| --- | --- | --- |
| M0 | 解析线程头 + 状态，CLI 输出统计 | `&str` 切片、`Option`、`Result`、模块划分 |
| M1 | 解析每个线程的栈帧（`at com.example...`）和锁信息（`locked` / `waiting to lock`） | 生命周期：`Frame<'a>` 借用原始文本还是自己持有 `String` |
| M2 | 检测死锁环（`waiting to lock` + `held by` 建图，找环） | `HashMap`、图遍历、`Index` 新类型、错误处理分层 |
| M3 | 输出格式：表格、颜色、`--json`（`serde`） | trait 设计、`Display`/`From`、`thiserror` vs `anyhow` |
| M4 | 大 dump 的性能：并行分析多个线程 / 多次快照对比 | `Send`/`Sync`、`rayon`、`Arc`、基准测试 |
| M5 | 发布到 crates.io：文档、CI（GitHub Actions）、CHANGELOG | 公开 API 的稳定与文档化 |
| M6 | 让真人用起来：贴给同事、收 issue、修 issue | 开源协作全流程，直接对接你的最终目标 |

### 三条工作规则

1. **先写 fixture 和测试，再写实现。** 手上有 `jstack` 输出就丢进 `tests/fixtures/`，先让测试红着。
2. **卡住 15 分钟就写最小复现。** 把 10 行左右的能复现代码贴给我，比贴一大段真实代码更快得到答案。
3. **每周 20 分钟复盘。** 把新踩的坑写进 `../rust-notes/`，下次忘了能查——这是你的长期资产。

### 目录

```text
jvminsight/
├── Cargo.toml
├── README.md                     ← 你在这里
├── src/
│   ├── main.rs                   ← CLI（已写好）
│   ├── lib.rs
│   └── dump.rs                   ← 你要实现的部分（M0）
└── tests/
    ├── parse.rs                  ← 4 个测试，M0 的目标
    ├── real_dump.rs              ← 6 个测试，M0.5 的目标（真实 dump 回归）
    ├── frames_locks.rs           ← 7 个测试，M1 的目标（栈帧与锁）
    └── fixtures/
        ├── thread-dump.txt       ← 精简版（合成样本）
        └── real-dump.txt         ← 真实 jstack 输出（23 个线程，含死锁）
```
