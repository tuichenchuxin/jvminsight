//! M2.5 的目标：让摘要的文本输出稳定、可断言。

use jvminsight::{dump::Dump, report::render_summary};

const REAL: &str = include_str!("fixtures/real-dump.txt");

#[test]
fn 真实dump_摘要输出() {
    let dump = Dump::parse(REAL);
    let output = render_summary(&dump, "real-dump.txt");

    let expected = "\
文件: real-dump.txt
线程总数: 23
状态分布:
  RUNNABLE       15
  BLOCKED        2
  WAITING        3
  TIMED_WAITING  3
发现 1 个死锁:
  worker-A -> worker-B -> worker-A
";

    assert_eq!(output, expected);
}

#[test]
fn 没有死锁时输出一行提示() {
    let text = r#"
"t1" #1 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x1 nid=0x1 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0xaaaa> (a java.lang.Object)

"t2" #2 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x2 nid=0x2 runnable  [0x0]
   java.lang.Thread.State: RUNNABLE
	- locked <0xaaaa> (a java.lang.Object)
"#;

    let dump = Dump::parse(text);
    let output = render_summary(&dump, "chain.txt");

    assert!(output.contains("线程总数: 2"), "输出：\n{output}");
    assert!(output.ends_with("未发现死锁\n"), "输出：\n{output}");
}

#[test]
fn 三线程环保持等待顺序并旋转到最小名字() {
    let text = r#"
"c" #3 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x3 nid=0x3 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0x2> (a java.lang.Object)
	- locked <0x1> (a java.lang.Object)

"a" #1 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x1 nid=0x1 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0x1> (a java.lang.Object)
	- locked <0x3> (a java.lang.Object)

"b" #2 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x2 nid=0x2 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0x3> (a java.lang.Object)
	- locked <0x2> (a java.lang.Object)
"#;

    let dump = Dump::parse(text);
    let output = render_summary(&dump, "three.txt");

    // 真实关系是 a 等 c、c 等 b、b 等 a。
    // 不能排序成 a -> b -> c -> a —— 那会把箭头含义改成 "a 等 b"。
    // 允许的等价写法是任意旋转，这里约定旋转到名字最小的线程开头。
    assert!(
        output.contains("发现 1 个死锁:\n  a -> c -> b -> a\n"),
        "输出：\n{output}"
    );
}

#[test]
fn 多个死锁每个都缩进() {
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
    let output = render_summary(&dump, "two-pairs.txt");

    assert!(
        output.contains("发现 2 个死锁:\n  a -> b -> a\n  c -> d -> c\n"),
        "每个死锁都要缩进两格，输出：\n{output}"
    );
}
