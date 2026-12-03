//! M4 的目标：并行分析多个文件，顺序稳定，单个失败不影响其它文件。
//!
//! `batch::analyze` 目前是 `todo!()`，所以下面的测试都会 panic。

use jvminsight::{batch, dump::Dump, loader};
use std::path::PathBuf;

fn p(path: &str) -> PathBuf {
    PathBuf::from(path)
}

const REAL: &str = "tests/fixtures/real-dump.txt";
const SYNTH: &str = "tests/fixtures/thread-dump.txt";
const MISSING: &str = "tests/fixtures/definitely-missing.txt";

#[test]
fn 并行分析多个文件且保持输入顺序() {
    let paths = vec![p(REAL), p(SYNTH), p(REAL)];
    let results = batch::analyze(&paths);

    assert_eq!(results.len(), 3);
    assert_eq!(results[0].path, p(REAL));
    assert_eq!(results[1].path, p(SYNTH));
    assert_eq!(results[2].path, p(REAL));

    let counts: Vec<usize> = results
        .iter()
        .map(|r| {
            r.result
                .as_ref()
                .expect("这三个文件都应当能解析")
                .threads
                .len()
        })
        .collect();
    assert_eq!(counts, [23, 5, 23]);
}

#[test]
fn 单个文件失败不影响其它文件() {
    let paths = vec![p(REAL), p(MISSING), p(SYNTH)];
    let results = batch::analyze(&paths);

    assert_eq!(results.len(), 3);
    assert!(results[0].result.is_ok(), "第一个文件应当成功");
    assert!(results[1].result.is_err(), "第二个文件应当失败");
    assert!(results[2].result.is_ok(), "第三个文件应当成功");
    assert_eq!(results[2].path, p(SYNTH));
}

#[test]
fn 空输入返回空结果() {
    assert!(batch::analyze(&[]).is_empty());
}

#[test]
fn 并行结果与串行一致() {
    let paths = vec![p(REAL), p(SYNTH)];

    let parallel = batch::analyze(&paths);
    let sequential: Vec<Dump> = paths
        .iter()
        .map(|path| loader::load(path).expect("串行读取应当成功"))
        .collect();

    for (item, expected) in parallel.iter().zip(sequential.iter()) {
        let dump = item.result.as_ref().expect("并行读取应当成功");
        assert_eq!(dump.threads.len(), expected.threads.len());
        assert_eq!(
            dump.deadlock_cycles().len(),
            expected.deadlock_cycles().len()
        );
    }
}

#[test]
fn dump_是_send_sync() {
    // 编译期断言：将来如果有人给 Dump 加了 Rc/RefCell，这里会直接编译失败
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Dump>();
}
