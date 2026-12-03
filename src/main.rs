use anyhow::Result;
use clap::Parser;
use jvminsight::{batch, report};
use std::path::PathBuf;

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
}

fn main() -> Result<()> {
    let args = Args::parse();

    if args.json && args.files.len() > 1 {
        anyhow::bail!("--json 目前只支持单个文件");
    }

    let results = batch::analyze(&args.files);
    let mut failures = 0usize;

    for item in &results {
        match &item.result {
            Ok(dump) => {
                let source = item.path.display().to_string();
                if args.json {
                    println!("{}", report::render_json(dump, &source)?);
                } else {
                    print!("{}", report::render_summary(dump, &source));
                    if results.len() > 1 {
                        println!();
                    }
                }
            }
            Err(error) => {
                eprintln!("{}: {error}", item.path.display());
                failures += 1;
            }
        }
    }

    if failures > 0 {
        anyhow::bail!("{failures} 个文件分析失败");
    }

    Ok(())
}
