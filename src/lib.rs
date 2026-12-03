//! jvminsight：解析 JVM thread dump 的小工具。
//!
//! 目前只覆盖 M0：线程列表与状态统计。后续里程碑见 README。

pub mod batch;
pub mod dump;
pub mod loader;
pub mod report;
