//! 端到端测试：直接跑编译出来的二进制，检查真实的 stdout / stderr / 退出码。

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_jvminsight");

fn run(args: &[&str]) -> std::process::Output {
    Command::new(BIN)
        .args(args)
        .output()
        .expect("应当能启动 jvminsight")
}

#[test]
fn 文本模式输出摘要和死锁() {
    let output = run(&["tests/fixtures/real-dump.txt"]);

    assert!(output.status.success(), "退出码：{:?}", output.status);
    let stdout = String::from_utf8(output.stdout).expect("stdout 是 UTF-8");
    assert!(stdout.contains("线程总数: 23"), "输出：\n{stdout}");
    assert!(
        stdout.contains("worker-A -> worker-B -> worker-A"),
        "输出：\n{stdout}"
    );
}

#[test]
fn json模式输出合法json() {
    let output = run(&["--json", "tests/fixtures/real-dump.txt"]);

    assert!(output.status.success(), "退出码：{:?}", output.status);
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout 必须是合法 JSON");
    assert_eq!(value["thread_count"], 23);
    assert_eq!(value["deadlocks"][0][0], "worker-A");
}

#[test]
fn 文件不存在时非零退出并说明原因() {
    let output = run(&["tests/fixtures/definitely-missing.txt"]);

    assert!(!output.status.success(), "缺失文件应当返回非零退出码");
    let stderr = String::from_utf8(output.stderr).expect("stderr 是 UTF-8");
    assert!(
        stderr.contains("definitely-missing.txt"),
        "stderr 应当带文件路径：\n{stderr}"
    );
}

#[test]
fn 多文件时_json_被拒绝() {
    let output = run(&[
        "--json",
        "tests/fixtures/real-dump.txt",
        "tests/fixtures/thread-dump.txt",
    ]);

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).expect("stderr 是 UTF-8");
    assert!(stderr.contains("--json"), "stderr：\n{stderr}");
}
