//! M2 的目标：从 `locks` 里找出互相等待的环。
//!
//! `Dump::deadlock_cycles()` 目前是 `todo!()`，所以下面的测试都会 panic。

use jvminsight::dump::Dump;

const REAL: &str = include_str!("fixtures/real-dump.txt");
const SYNTH: &str = include_str!("fixtures/thread-dump.txt");

fn sorted(cycle: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = cycle.iter().map(|s| s.to_string()).collect();
    names.sort();
    names
}

#[test]
fn 真实dump_检测到一对死锁() {
    let dump = Dump::parse(REAL);
    let cycles = dump.deadlock_cycles();

    assert_eq!(
        cycles.len(),
        1,
        "真实 dump 里恰好有一对死锁，实际：{cycles:?}"
    );
    assert_eq!(sorted(&cycles[0]), ["worker-A", "worker-B"]);
}

#[test]
fn object_wait_不算死锁边() {
    // parked-waiter 同时有 `waiting on <0x...>` 和 `locked <0x...>`，地址还一样。
    // `Object.wait()` 会释放 monitor，所以这不是"等自己持有的锁"。
    let dump = Dump::parse(REAL);
    let cycles = dump.deadlock_cycles();

    for cycle in &cycles {
        assert!(
            !cycle.contains(&"parked-waiter"),
            "parked-waiter 的 waiting on 被当成了等锁：{cycle:?}"
        );
    }
    assert_eq!(cycles.len(), 1, "只应报 worker-A / worker-B 那一对");
}

#[test]
fn parking_to_wait_不算死锁边() {
    // 合成样本里 main 有一条 `parking to wait for <...>`，它不是 monitor 等待。
    let dump = Dump::parse(SYNTH);
    let cycles = dump.deadlock_cycles();

    assert_eq!(
        cycles.len(),
        1,
        "合成样本里只有 worker-1 / worker-2 一对死锁"
    );
    assert_eq!(sorted(&cycles[0]), ["worker-1", "worker-2"]);
    for cycle in &cycles {
        assert!(!cycle.contains(&"main"), "parking 被当成了等锁：{cycle:?}");
    }
}

#[test]
fn 链条没有闭环时不报死锁() {
    // t1 等 t2 持有的锁，但 t2 没有在等任何人 → 不是死锁
    let text = r#"
"t1" #1 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x1 nid=0x1 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	at App.run(App.java:1)
	- waiting to lock <0xaaaa> (a java.lang.Object)

"t2" #2 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x2 nid=0x2 runnable  [0x0]
   java.lang.Thread.State: RUNNABLE
	at App.run2(App.java:2)
	- locked <0xaaaa> (a java.lang.Object)
"#;

    let dump = Dump::parse(text);
    assert_eq!(dump.threads.len(), 2, "前置条件：两个线程都要解析出来");
    assert!(
        dump.deadlock_cycles().is_empty(),
        "这条链没有闭环，不该报死锁：{:?}",
        dump.deadlock_cycles()
    );
}

#[test]
fn 三线程环能检测到() {
    // a 等 c 持有的 0x1，c 等 b 持有的 0x2，b 等 a 持有的 0x3
    let text = r#"
"a" #1 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x1 nid=0x1 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0x1> (a java.lang.Object)
	- locked <0x3> (a java.lang.Object)

"b" #2 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x2 nid=0x2 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0x3> (a java.lang.Object)
	- locked <0x2> (a java.lang.Object)

"c" #3 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x3 nid=0x3 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0x2> (a java.lang.Object)
	- locked <0x1> (a java.lang.Object)
"#;

    let dump = Dump::parse(text);
    assert_eq!(dump.threads.len(), 3, "前置条件：三个线程都要解析出来");

    let cycles = dump.deadlock_cycles();
    assert_eq!(cycles.len(), 1, "同一个环不应该被报多次：{cycles:?}");
    assert_eq!(sorted(&cycles[0]), ["a", "b", "c"]);
}

#[test]
fn 两对互不相干的死锁都能找到() {
    let text = r#"
"a" #1 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x1 nid=0x1 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0x2> (a java.lang.Object)
	- locked <0x1> (a java.lang.Object)

"b" #2 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x2 nid=0x2 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0x1> (a java.lang.Object)
	- locked <0x2> (a java.lang.Object)

"c" #3 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x3 nid=0x3 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0x4> (a java.lang.Object)
	- locked <0x3> (a java.lang.Object)

"d" #4 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x4 nid=0x4 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0x3> (a java.lang.Object)
	- locked <0x4> (a java.lang.Object)
"#;

    let dump = Dump::parse(text);
    assert_eq!(dump.threads.len(), 4);

    let mut cycles: Vec<Vec<String>> = dump.deadlock_cycles().iter().map(|c| sorted(c)).collect();
    cycles.sort();

    assert_eq!(
        cycles,
        vec![
            vec!["a".to_string(), "b".to_string()],
            vec!["c".to_string(), "d".to_string()],
        ]
    );
}

#[test]
fn 尾巴线程不会混进环里() {
    // t 在等 a 持有的锁，但 t 自己不在环上
    let text = r#"
"t" #1 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x1 nid=0x1 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0x9> (a java.lang.Object)

"a" #2 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x2 nid=0x2 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0x2> (a java.lang.Object)
	- locked <0x9> (a java.lang.Object)

"b" #3 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x3 nid=0x3 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0x9> (a java.lang.Object)
	- locked <0x2> (a java.lang.Object)
"#;

    let dump = Dump::parse(text);
    assert_eq!(dump.threads.len(), 3);

    let cycles = dump.deadlock_cycles();
    assert_eq!(cycles.len(), 1, "只应报 a/b 这个环：{cycles:?}");
    assert_eq!(sorted(&cycles[0]), ["a", "b"]);
}
