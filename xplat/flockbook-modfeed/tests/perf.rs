//! Timing of the commands the mod polls, end to end: the helper binary on a fake herdr-core, with a large synthetic
//! Claude Code log. Not a check: run it by hand, in release, and read the table it prints.
//!
//! ```sh
//! cargo test --release -p flockbook-modfeed --test perf -- --ignored --nocapture
//! ```
//! `PERF_MB` sets the log size (default 60), `PERF_N` the runs per command (default 20).
#![cfg(unix)]
#![allow(clippy::print_stdout, reason = "the table is the output")]

mod common;
use common::{claude, FakeHc};
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

fn ts(s: u64) -> String {
    let (h, m, sec) = ((s / 3600) % 24, (s / 60) % 60, s % 60);
    format!("2026-11-03T{h:02}:{m:02}:{sec:02}.000Z")
}

/// One turn: a prompt, some text, tool calls with outputs of a few KB, a final reply with links.
fn turn(i: u64, out: &mut Vec<String>) {
    let t = i * 30;
    out.push(json!({"type":"user","uuid":format!("u{i}"),"timestamp":ts(t),"message":{"role":"user","content":format!("Please fix issue {i} in the parser, see https://example.com/issue/{i}")}}).to_string());
    for k in 0..4 {
        let call = format!("c{i}-{k}");
        let cmd = if k % 2 == 0 { format!("cargo test -p parser t{i}") } else { format!("cat src/file{k}.rs") };
        out.push(json!({"type":"assistant","uuid":format!("a{i}-{k}"),"timestamp":ts(t+k+1),"message":{"role":"assistant","model":"claude-opus","content":[
            {"type":"text","text":format!("Step {k}: I will look at `src/file{k}.rs` and run the tests. Needle{i}.")},
            {"type":"tool_use","id":call,"name":"Bash","input":{"command":cmd}}]}}).to_string());
        let body: String = (0..120).map(|n| format!("line {n} of output for call {call}: some compiler text here\n")).collect();
        out.push(json!({"type":"user","uuid":format!("r{i}-{k}"),"timestamp":ts(t+k+2),"message":{"role":"user","content":[
            {"type":"tool_result","tool_use_id":call,"content":body,"is_error":false}]}}).to_string());
    }
    out.push(json!({"type":"assistant","uuid":format!("z{i}"),"timestamp":ts(t+20),"message":{"role":"assistant","model":"claude-opus","content":[
        {"type":"text","text":format!("Fixed issue {i}. See [the docs](https://docs.example.com/p{i}) and `docs/notes-{i}.md`.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn main() {{}}\n```")}]}}).to_string());
}

/// A log of whole turns, `mb` MB or a little more.
fn write_log(path: &Path, mb: u64) {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let (mut i, mut size) = (0, 0u64);
    while size < mb * 1024 * 1024 {
        let mut lines = vec![];
        turn(i, &mut lines);
        for l in lines {
            size += l.len() as u64 + 1;
            writeln!(f, "{l}").unwrap();
        }
        i += 1;
    }
}

fn run(sock: &str, home: &Path, args: &[&str]) -> (f64, Vec<Value>) {
    let t = Instant::now();
    // PERF_WRAP: a program to run the helper under (valgrind --tool=callgrind …), split at spaces.
    let wrap: Vec<String> = std::env::var("PERF_WRAP").map(|w| w.split(' ').map(String::from).collect()).unwrap_or_default();
    let bin = env!("CARGO_BIN_EXE_flockbook-modfeed");
    let mut c = match wrap.split_first() {
        Some((w, rest)) => {
            let mut c = Command::new(w);
            c.args(rest).arg(bin);
            c
        }
        None => Command::new(bin),
    };
    let out = c.args(args).env_clear().env("HC_SOCKET", sock).env("HOME", home).output().unwrap();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    let lines = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    (ms, lines)
}

fn stats(name: &str, v: &mut [f64]) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = v[v.len() / 2];
    let mean = v.iter().sum::<f64>() / v.len() as f64;
    println!("{name:<34} median {med:>9.2} ms   mean {mean:>9.2} ms   max {:>9.2} ms", v[v.len() - 1]);
}

#[test]
#[ignore = "timing, by hand"]
fn perf() {
    let mb: u64 = std::env::var("PERF_MB").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
    let n: usize = std::env::var("PERF_N").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let cache = dir.path().join("cache.json");
    let cache_s = cache.to_string_lossy().to_string();
    let fake = FakeHc::start();
    fake.set_terminals(vec![claude("t1", "idle", "idle")]);
    fake.set_screen("t1", "> \n");
    let sock = fake.path.clone();
    run(&sock, &home, &["glance", "--cache", &cache_s]);

    let log = dir.path().join("s.jsonl");
    write_log(&log, mb);
    let mut c: Value = serde_json::from_slice(&std::fs::read(&cache).unwrap()).unwrap();
    c["entries"]["t1"]["path"] = json!(log);
    std::fs::write(&cache, c.to_string()).unwrap();
    println!("log: {} MB", std::fs::metadata(&log).unwrap().len() / 1024 / 1024);

    let bench = |name: &str, args: &[&str]| {
        let mut v = vec![];
        for _ in 0..n {
            v.push(run(&sock, &home, args).0);
        }
        stats(name, &mut v);
    };
    bench("version", &["version"]);

    // feed: the first read, then the 2 s poll with nothing new, then the poll after the log grew.
    let mut first = vec![];
    let mut cursor = String::new();
    for _ in 0..n {
        let (ms, l) = run(&sock, &home, &["feed", "--terminal", "t1", "--cache", &cache_s, "--pictures"]);
        first.push(ms);
        cursor = l.iter().find(|x| x["type"] == "log").and_then(|x| x["cursor"].as_str()).unwrap_or_default().to_string();
    }
    stats("feed (first)", &mut first);
    assert!(!cursor.is_empty());
    bench("feed (unchanged)", &["feed", "--terminal", "t1", "--cache", &cache_s, "--pictures", "--cursor", &cursor]);
    let mut grew = vec![];
    for i in 1_000_000..1_000_000 + n as u64 {
        {
            let mut lines = vec![];
            turn(i, &mut lines);
            let mut f = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
            for l in lines {
                writeln!(f, "{l}").unwrap();
            }
        }
        let (ms, l) = run(&sock, &home, &["feed", "--terminal", "t1", "--cache", &cache_s, "--pictures", "--cursor", &cursor]);
        cursor = l.iter().find(|x| x["type"] == "log").and_then(|x| x["cursor"].as_str()).unwrap_or_default().to_string();
        grew.push(ms);
    }
    stats("feed (log grew)", &mut grew);
    bench("status", &["status", "--terminal", "t1", "--cache", &cache_s]);
    bench("card", &["card", "--terminal", "t1", "--cache", &cache_s]);
    bench("queue", &["queue", "--terminal", "t1", "--cache", &cache_s]);
    bench("glance", &["glance", "--cache", &cache_s]);
    bench("commands", &["commands", "--terminal", "t1", "--cache", &cache_s]);
    // resources: first read (whole log), then the 5 s poll with its cursor.
    let mut rf = vec![];
    let mut rc = String::new();
    for _ in 0..n.min(5) {
        let (ms, l) = run(&sock, &home, &["resources", "--terminal", "t1", "--cache", &cache_s]);
        rf.push(ms);
        rc = l.last().and_then(|x| x["cursor"].as_str()).unwrap_or_default().to_string();
    }
    stats("resources (first)", &mut rf);
    bench("resources (since)", &["resources", "--terminal", "t1", "--cache", &cache_s, "--since", &rc]);
    let mut parts = vec![];
    for _ in 0..n.min(10) {
        let _ = std::fs::remove_dir_all(dir.path().join("resources"));
        parts.push(run(&sock, &home, &["resources", "--terminal", "t1", "--cache", &cache_s, "--chunk", "8388608"]).0);
    }
    stats("resources (first part shown)", &mut parts);
    let one = run(&sock, &home, &["search", "--terminal", "t1", "--cache", &cache_s, "--q", "needle5"]).0;
    println!("search (the first in this log) {one:.2} ms");
    bench("search (first part)", &["search", "--terminal", "t1", "--cache", &cache_s, "--q", "needle5"]);
    bench("search (one hit)", &["search", "--terminal", "t1", "--cache", &cache_s, "--q", "needle777"]);
    bench("search (no hit)", &["search", "--terminal", "t1", "--cache", &cache_s, "--q", "zebra"]);
    bench("search (common word)", &["search", "--terminal", "t1", "--cache", &cache_s, "--q", "parser"]);
}

/// Where `search`'s time goes, in process: the read, the parse, the rows.
#[test]
#[ignore = "timing, by hand"]
fn phases() {
    let mb: u64 = std::env::var("PERF_MB").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("s.jsonl");
    write_log(&log, mb);
    let size = std::fs::metadata(&log).unwrap().len();
    let t = Instant::now();
    let r = modfeedkit::tail::read_before(&log, size, 64 * 1024 * 1024).unwrap();
    println!("read_before 64MB: {:.1} ms ({} lines)", t.elapsed().as_secs_f64() * 1e3, r.lines.len());
    let t = Instant::now();
    let mut n = 0usize;
    for l in &r.lines {
        if let Ok(serde_json::Value::Object(o)) = serde_json::from_str::<serde_json::Value>(l) {
            n += o.len();
        }
    }
    println!("serde Value parse only: {:.1} ms ({n})", t.elapsed().as_secs_f64() * 1e3);
    let t = Instant::now();
    let items = modfeedkit::tail::items_at(&r);
    println!("items_at: {:.1} ms ({} items)", t.elapsed().as_secs_f64() * 1e3, items.len());
    let t = Instant::now();
    let mut out = modfeedkit::protocol::JsonLines::new();
    let d = modfeedkit::search::run(&log, "needle5", None, 64 * 1024 * 1024, 500, false, &mut out).unwrap();
    println!("search::run: {:.1} ms ({} hits)", t.elapsed().as_secs_f64() * 1e3, d.hits);
    let tail = modfeedkit::tail::read(&log, None, 2 * 1024 * 1024).unwrap();
    let t = Instant::now();
    let it = modfeedkit::tail::items_at(&tail);
    println!("items_at 2MB: {:.2} ms", t.elapsed().as_secs_f64() * 1e3);
    let t = Instant::now();
    let rs = modfeedkit::rows::rows(&it, &chrono::Utc::now(), &chrono::Utc);
    println!("rows 2MB: {:.2} ms ({} rows)", t.elapsed().as_secs_f64() * 1e3, rs.len());
}
