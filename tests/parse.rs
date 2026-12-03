//! M0 的目标：让这 4 个测试全部通过。

use jvminsight::dump::{Dump, ThreadState};

const SAMPLE: &str = include_str!("fixtures/thread-dump.txt");

#[test]
fn 解析出全部线程() {
    let dump = Dump::parse(SAMPLE);

    let names: Vec<&str> = dump.threads.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "main",
            "Reference Handler",
            "worker-1",
            "worker-2",
            "http-nio-8080-exec-1",
        ],
        "线程名和顺序都要对；注意 dump 末尾的栈信息段里也出现了 \"worker-1\": 这样的行，它不是线程头"
    );
}

#[test]
fn 解析线程状态() {
    let dump = Dump::parse(SAMPLE);
    let states: Vec<&ThreadState> = dump.threads.iter().map(|t| &t.state).collect();

    assert_eq!(
        states,
        [
            &ThreadState::Waiting,      // main
            &ThreadState::Runnable,     // Reference Handler
            &ThreadState::Blocked,      // worker-1
            &ThreadState::Blocked,      // worker-2
            &ThreadState::TimedWaiting, // http-nio-8080-exec-1
        ]
    );
}

#[test]
fn 解析_nid() {
    let dump = Dump::parse(SAMPLE);

    assert_eq!(dump.threads[0].nid, "0xa303"); // main
    assert_eq!(dump.threads[2].nid, "0xa305"); // worker-1
    assert_eq!(dump.threads[4].nid, "0xa307"); // http-nio-8080-exec-1
}

#[test]
fn 按状态计数() {
    let dump = Dump::parse(SAMPLE);
    let counts = dump.state_counts();

    assert_eq!(counts.get(&ThreadState::Blocked), Some(&2));
    assert_eq!(counts.get(&ThreadState::Waiting), Some(&1));
    assert_eq!(counts.get(&ThreadState::TimedWaiting), Some(&1));
    assert_eq!(counts.get(&ThreadState::Runnable), Some(&1));
    // 总共 5 个线程，不能多也不能少
    assert_eq!(counts.values().sum::<usize>(), 5);
}
