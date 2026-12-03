//! M3 的目标：`--json` 输出稳定、字段可断言。
//!
//! `report::render_json` 目前是 `todo!()`，所以下面的测试都会 panic。

use jvminsight::{dump::Dump, report::render_json};
use serde_json::Value;

const REAL: &str = include_str!("fixtures/real-dump.txt");

fn to_json(dump: &Dump, source: &str) -> Value {
    let text = render_json(dump, source).expect("序列化成 JSON 不应该失败");
    serde_json::from_str(&text).expect("输出必须是合法 JSON")
}

#[test]
fn 真实dump_json_顶层字段() {
    let dump = Dump::parse(REAL);
    let value = to_json(&dump, "real-dump.txt");

    assert_eq!(value["source"], "real-dump.txt");
    assert_eq!(value["thread_count"], 23);
    assert_eq!(value["states"]["RUNNABLE"], 15);
    assert_eq!(value["states"]["BLOCKED"], 2);
    assert_eq!(value["states"]["WAITING"], 3);
    assert_eq!(value["states"]["TIMED_WAITING"], 3);

    let threads = value["threads"].as_array().expect("threads 必须是数组");
    assert_eq!(threads.len(), 23);

    let worker_a = threads
        .iter()
        .find(|t| t["name"] == "worker-A")
        .expect("threads 里应当有 worker-A");
    assert_eq!(worker_a["nid"], "0x6603");
    assert_eq!(worker_a["state"], "BLOCKED");
    assert_eq!(worker_a["frames"], 3);
    assert_eq!(worker_a["locks"], 2);
}

#[test]
fn 真实dump_json_死锁是数组的数组() {
    let dump = Dump::parse(REAL);
    let value = to_json(&dump, "real-dump.txt");

    let deadlocks = value["deadlocks"].as_array().expect("deadlocks 必须是数组");
    assert_eq!(deadlocks.len(), 1);
    assert_eq!(deadlocks[0][0], "worker-A");
    assert_eq!(deadlocks[0][1], "worker-B");
}

#[test]
fn 没有死锁时_deadlocks_是空数组() {
    // t1 等 t2 持有的锁，但 t2 不在等人
    let text = r#"
"t1" #1 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x1 nid=0x1 waiting for monitor entry  [0x0]
   java.lang.Thread.State: BLOCKED (on object monitor)
	- waiting to lock <0xaaaa> (a java.lang.Object)

"t2" #2 prio=5 os_prio=31 cpu=1.00ms elapsed=1.00s tid=0x2 nid=0x2 runnable  [0x0]
   java.lang.Thread.State: RUNNABLE
	- locked <0xaaaa> (a java.lang.Object)
"#;

    let dump = Dump::parse(text);
    let value = to_json(&dump, "chain.txt");

    assert_eq!(value["deadlocks"], serde_json::json!([]));
    assert_eq!(value["thread_count"], 2);
}
