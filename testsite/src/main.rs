//! Run the SpiderCraft test site:
//! `spidercraft-testsite [--port 8080] [--pages 10000] [--lifetime-secs N]`.
//!
//! `--lifetime-secs` makes the site exit on its own after N seconds, so scripted
//! runs (benchmarks) never need to kill the process.

use std::time::Duration;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut port: u16 = 8080;
    let mut pages: u64 = 10_000;
    let mut lifetime: Option<u64> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .ok_or_else(|| anyhow::anyhow!("{name} needs a value"))
        };
        match a.as_str() {
            "--port" => port = value("--port")?.parse()?,
            "--pages" => pages = value("--pages")?.parse()?,
            "--lifetime-secs" => lifetime = Some(value("--lifetime-secs")?.parse()?),
            "-h" | "--help" => {
                println!(
                    "spidercraft-testsite [--port 8080] [--pages 10000] [--lifetime-secs N]\nServes the fault-planted test site on 127.0.0.1."
                );
                return Ok(());
            }
            other => anyhow::bail!("unknown argument {other}"),
        }
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).await?;
    println!(
        "SpiderCraft test site on http://127.0.0.1:{port}/ (generated pages: {pages}). Ctrl+C to stop."
    );
    match lifetime {
        Some(secs) => {
            tokio::select! {
                r = spidercraft_testsite::serve(listener, pages) => r?,
                _ = tokio::time::sleep(Duration::from_secs(secs)) => {
                    println!("Lifetime of {secs} s reached; exiting.");
                }
            }
        }
        None => spidercraft_testsite::serve(listener, pages).await?,
    }
    Ok(())
}
