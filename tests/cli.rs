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
fn 多文件_json_输出数组() {
    let output = run(&[
        "--json",
        "tests/fixtures/real-dump.txt",
        "tests/fixtures/thread-dump.txt",
    ]);

    assert!(
        output.status.success(),
        "stderr：{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("多文件时 stdout 应当是合法 JSON");
    let items = value.as_array().expect("多文件时应当输出 JSON 数组");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["thread_count"], 23);
    assert_eq!(items[1]["thread_count"], 5);
    assert_eq!(items[0]["deadlocks"][0][0], "worker-A");
    assert_eq!(items[1]["deadlocks"][0][0], "worker-1");
}

#[test]
fn 多文件文本输出之间有空行() {
    let output = run(&[
        "tests/fixtures/real-dump.txt",
        "tests/fixtures/thread-dump.txt",
    ]);

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("stdout 是 UTF-8");
    assert!(
        stdout.contains("\n\n文件: tests/fixtures/thread-dump.txt"),
        "两个文件的摘要之间应当有一个空行，实际：\n{stdout}"
    );
}

#[test]
fn 多文件_json_部分失败时仍输出成功文件() {
    let output = run(&[
        "--json",
        "tests/fixtures/real-dump.txt",
        "tests/fixtures/definitely-missing.txt",
    ]);

    assert_eq!(output.status.code(), Some(1), "有文件失败时退出码应当是 1");

    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("失败不影响已成功文件的 JSON 数组");
    let items = value.as_array().expect("应当输出 JSON 数组");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["thread_count"], 23);

    let stderr = String::from_utf8(output.stderr).expect("stderr 是 UTF-8");
    assert!(
        stderr.contains("definitely-missing.txt"),
        "stderr：\n{stderr}"
    );
}

#[test]
fn fail_on_deadlock_命中时退出码2() {
    let output = run(&["--fail-on-deadlock", "tests/fixtures/real-dump.txt"]);

    assert_eq!(output.status.code(), Some(2), "检测到死锁应当退出码 2");
    let stderr = String::from_utf8(output.stderr).expect("stderr 是 UTF-8");
    assert!(stderr.contains("死锁"), "stderr：\n{stderr}");

    // 退出码变了，但报告本身仍要正常输出
    let stdout = String::from_utf8(output.stdout).expect("stdout 是 UTF-8");
    assert!(stdout.contains("worker-A -> worker-B -> worker-A"));
}

#[test]
fn fail_on_deadlock_未命中时退出码0() {
    let output = run(&["--fail-on-deadlock", "tests/fixtures/no-deadlock.txt"]);

    assert!(
        output.status.success(),
        "没有死锁时应当成功退出，实际：{:?}",
        output.status
    );
    let stdout = String::from_utf8(output.stdout).expect("stdout 是 UTF-8");
    assert!(stdout.contains("未发现死锁"), "stdout：\n{stdout}");
}
