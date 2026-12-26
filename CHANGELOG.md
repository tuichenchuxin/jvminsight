# Changelog

本项目的重要变更都记录在这里。
格式参考 [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)，
版本号遵循 [Semantic Versioning](https://semver.org/spec/v2.0.0.html)。

## [Unreleased]

## [0.1.1] - 2026-12-26

### Added

- `--fail-on-deadlock`：检测到死锁时以退出码 2 结束，方便在 CI 里阻塞构建（[#1](https://github.com/tuichenchuxin/jvminsight/issues/1)）
- 多文件 `--json` 输出 JSON 数组，顺序与输入一致；单文件仍输出一个 JSON 对象（[#2](https://github.com/tuichenchuxin/jvminsight/issues/2)）
- 解析 `jstack -l` 的 ownable synchronizers（`- <0x...> (a ...)`），归类为 `LockKind::Locked`（[#3](https://github.com/tuichenchuxin/jvminsight/issues/3)）

## [0.1.0] - 2026-12-04

首个版本，已发布到 [crates.io](https://crates.io/crates/jvminsight)。

### Added

- 解析 `jstack` 输出的 thread dump，包含 Java 线程和无 `#编号` 的 VM 内部线程
- 线程状态统计，以及每个线程的栈帧解析（`at ...`，含 `Native Method` / `Unknown Source`）
- 锁事件解析：`locked` / `waiting to lock` / `waiting on` / `parking to wait for`
- monitor 死锁环检测；`Object.wait()` 与 AQS parking 不会被误判为死锁边
- 文本摘要输出和 `--json` 输出
- 多文件并行分析（scoped threads），顺序与输入一致
- 分层错误处理：`LoadError` 区分 IO 失败与"不是 thread dump"，并保留 `source()` 链

[0.1.0]: https://github.com/tuichenchuxin/jvminsight/releases/tag/v0.1.0
[0.1.1]: https://github.com/tuichenchuxin/jvminsight/releases/tag/v0.1.1
