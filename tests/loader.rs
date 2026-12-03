//! M3.5 的目标：错误要可枚举、可 match，也要能打印出有用的信息。
//!
//! `loader::load` 目前是 `todo!()`，所以下面的测试都会 panic。

use jvminsight::loader::{self, LoadError};

const REAL: &str = "tests/fixtures/real-dump.txt";
const MISSING: &str = "tests/fixtures/definitely-missing.txt";

#[test]
fn 读取正常的dump() {
    let dump = loader::load(REAL).expect("fixture 应当能读出来");
    assert_eq!(dump.threads.len(), 23);
}

#[test]
fn 文件不存在时是_io_错误() {
    let error = loader::load(MISSING).expect_err("文件不存在应当报错");

    match error {
        LoadError::Io { path, source } => {
            assert!(path.ends_with("definitely-missing.txt"), "路径：{path:?}");
            assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
        }
        other => panic!("期望 LoadError::Io，实际是 {other:?}"),
    }
}

#[test]
fn 读不出线程时是_no_threads() {
    let path = std::env::temp_dir().join("jvminsight-not-a-dump.txt");
    std::fs::write(&path, "hello\nworld\n").expect("写临时文件");

    let error = loader::load(&path).expect_err("这段文本里没有线程");
    assert!(
        matches!(error, LoadError::NoThreads { .. }),
        "期望 LoadError::NoThreads，实际是 {error:?}"
    );

    let _ = std::fs::remove_file(&path);
}

#[test]
fn 错误信息里带路径() {
    let error = loader::load(MISSING).expect_err("文件不存在应当报错");
    let message = error.to_string();
    assert!(
        message.contains("definitely-missing.txt"),
        "错误信息应当带路径，实际是：{message}"
    );
}

#[test]
fn 底层_io_错误挂在_source_上() {
    use std::error::Error;

    let error = loader::load(MISSING).expect_err("文件不存在应当报错");
    let source = error.source().expect("Io 错误应当有 source");
    assert_eq!(
        source
            .downcast_ref::<std::io::Error>()
            .expect("source 应当是 io::Error")
            .kind(),
        std::io::ErrorKind::NotFound
    );
}
