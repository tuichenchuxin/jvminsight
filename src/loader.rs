//! 把"读取文件 + 解析"合成一个带类型的操作。
//!
//! 错误分两层：
//! - 库里用**可枚举**的 `LoadError`，调用方可以 `match` 出具体原因；
//! - `main` 里用 `anyhow` 把它变得更友好，并补上"在做什么"的上下文。
//!
//! 这里先手写 `Display` / `Error`，因为 `thiserror` 生成的就是这些样板；
//! 理解了 `source()` 怎么把底层 IO 错误挂成 "Caused by"，再换 `thiserror` 就是纯语法糖。

use crate::dump::Dump;
use std::fmt;
use std::fs::read_to_string;
use std::path::{Path, PathBuf};

/// 读取或解析 dump 文件时可能出现的错误。
#[derive(Debug)]
pub enum LoadError {
    /// 文件读不出来（不存在、没权限、不是 UTF-8……）
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    /// 读到了内容，但没有解析出任何线程
    NoThreads { path: PathBuf },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io { path, .. } => write!(f, "读取 {} 失败", path.display()),
            LoadError::NoThreads { path } => write!(
                f,
                "{} 里没有解析到任何线程，可能不是 JVM thread dump",
                path.display()
            ),
        }
    }
}

impl std::error::Error for LoadError {
    /// 把底层 IO 错误暴露出去，`anyhow` 打印时会显示成 "Caused by: ..."
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LoadError::Io { source, .. } => Some(source),
            LoadError::NoThreads { .. } => None,
        }
    }
}

/// 读文件并解析成 `Dump`。
///
/// 需要你实现的部分：
///
/// 1. 用 `std::fs::read_to_string` 读文件，失败时映射成 `LoadError::Io`；
/// 2. 用 `Dump::parse` 解析；
/// 3. 如果一个线程都没有，返回 `LoadError::NoThreads`
///    （否则空文件会被当成"健康，没有死锁"）。
pub fn load(path: impl AsRef<Path>) -> Result<Dump, LoadError> {
    match read_to_string(&path) {
        Ok(s) => {
            let dump = Dump::parse(&s);
            if dump.threads.is_empty() {
                return Err::<Dump, LoadError>(LoadError::NoThreads {
                    path: path.as_ref().to_path_buf(),
                });
            };
            Ok(dump)
        }
        Err(error) => Err(LoadError::Io {
            path: path.as_ref().to_path_buf(),
            source: error,
        }),
    }
}
