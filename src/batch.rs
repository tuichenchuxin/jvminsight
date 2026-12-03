//! 并行分析多个 dump 文件。
//!
//! 为什么用 `std::thread::scope` 而不是 `std::thread::spawn`：
//! `spawn` 要求闭包 `'static`，只能把 `PathBuf` 全部 clone 进线程；
//! `scope` 允许线程借用外部的 `&[PathBuf]`，作用域结束时自动 join。
//!
//! 为什么能跨线程：`PathBuf` / `Path` 是 `Send + Sync`，
//! `Dump` 的所有字段都是 `String` / `Vec` / 枚举，所以 `Dump: Send`。
//! 如果哪天给 `Thread` 加了 `Rc` 之类的字段，这段代码会**编译失败**——
//! 这正是 Rust 并发安全的核心：不用 review，编译器替你检查。

use crate::dump::Dump;
use crate::loader::{self, LoadError};
use std::path::PathBuf;
use std::thread;

/// 一个文件的分析结果。
///
/// 失败不中断整批：每个文件各自带 `Result`，调用方可以决定
/// 是"部分成功继续"还是"有任何失败就退出"。
#[derive(Debug)]
pub struct FileResult {
    pub path: PathBuf,
    pub result: Result<Dump, LoadError>,
}

/// 并行读取并解析多个 dump 文件，返回顺序与输入顺序一致。
///
/// 提示：
///
/// 1. 用 `std::thread::scope(|scope| { ... })` 开作用域；
/// 2. 对每个 path 调 `scope.spawn(move || FileResult { ... })`，先把 handle 按顺序收起来；
/// 3. 再按顺序 `join()`，把结果 push 进 `Vec`——顺序就自动和输入一致了；
/// 4. `join()` 返回 `Result`（线程 panic 时会 `Err`），可以 `expect("分析线程不应 panic")`。
pub fn analyze(paths: &[PathBuf]) -> Vec<FileResult> {
    thread::scope(|scope| {
        let mut results = Vec::new();
        let mut threads = Vec::new();

        for path in paths {
            let handle = scope.spawn(move || FileResult {
                path: path.clone(),
                result: loader::load(path),
            });
            threads.push(handle);
        }
        for x in threads {
            results.push(x.join().unwrap());
        }
        results
    })
}
