use anyhow::Result;
use clap::Parser;
use jvminsight::{batch, report};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "jvminsight",
    version,
    about = "分析 JVM thread dump：线程状态统计与死锁检测"
)]
struct Args {
    /// 一个或多个 thread dump 文件（用 `jstack <pid> > dump.txt` 生成）
    #[arg(required = true)]
    files: Vec<PathBuf>,

    /// 以 JSON 输出，方便脚本消费
    #[arg(long)]
    json: bool,

    /// 检测到死锁时以退出码 2 结束（方便在 CI 里阻塞构建）
    #[arg(long)]
    fail_on_deadlock: bool,
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            // anyhow 的 Debug 输出带完整的 "Caused by" 链
            eprintln!("Error: {error:?}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode> {
    let args = Args::parse();

    let results = batch::analyze(&args.files);
    let mut failures = 0usize;
    let mut deadlock_found = false;
    let mut dumps = Vec::new();
    for item in &results {
        match &item.result {
            Ok(dump) => {
                if args.fail_on_deadlock && !dump.deadlock_cycles().is_empty() {
                    deadlock_found = true;
                }
                let source = item.path.display().to_string();
                dumps.push((dump, source));
            }
            Err(error) => {
                eprintln!("{}: {error}", item.path.display());
                failures += 1;
            }
        }
    }

    if !dumps.is_empty() {
        if args.json {
            if results.len() > 1 {
                println!("{}", report::render_json_multi(&dumps)?);
            } else {
                println!("{}", report::render_json(dumps[0].0, dumps[0].1.as_str())?);
            }
        } else {
            print!("{}", report::render_summaries(&dumps));
        }
    }

    if failures > 0 {
        anyhow::bail!("{failures} 个文件分析失败");
    }

    if deadlock_found {
        eprintln!("按 --fail-on-deadlock 要求：检测到死锁");
        return Ok(ExitCode::from(2));
    }

    Ok(ExitCode::SUCCESS)
}
