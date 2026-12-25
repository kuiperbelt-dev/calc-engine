//! Latency and memory numbers: `cargo run --release -p calc-engine --example bench`.
//! Prints one line per measurement.

use std::time::Instant;

use calc_engine::{Context, Notepad, evaluate, sample};

fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
        })
        .unwrap_or(0)
}

fn pct(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p) as usize]
}

fn report(name: &str, mut t: Vec<f64>) {
    t.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "{name:<46} p50 {:>8.3} ms  p95 {:>8.3} ms  max {:>8.3} ms  (n={})",
        pct(&t, 0.5),
        pct(&t, 0.95),
        t[t.len() - 1],
        t.len()
    );
}

fn main() {
    let rss0 = rss_kb();
    let t0 = Instant::now();
    let mut ctx = Context::new();
    ctx.set_today(2026, 12, 21).unwrap();
    let first = evaluate("2+3*4", &ctx).unwrap();
    println!(
        "cold start: first evaluate after process start {:.3} ms (result {})",
        t0.elapsed().as_secs_f64() * 1e3,
        first.text
    );
    println!(
        "rss: {} kB before, {} kB after the first evaluate",
        rss0,
        rss_kb()
    );

    let exprs = [
        "2+3*4",
        "sqrt(2)^2",
        "60 mph to km/h",
        "sin(30 degrees)",
        "2^100",
        "20% of 80",
        "0.1+0.2",
        "5 ft in cm",
        "80 + 15%",
        "today + 3 weeks",
        "1/3",
        "12 in to ft",
    ];
    let mut t = Vec::new();
    for i in 0..6000 {
        let a = Instant::now();
        let _ = evaluate(exprs[i % exprs.len()], &ctx);
        t.push(a.elapsed().as_secs_f64() * 1e3);
    }
    report("evaluate, 12 mixed expressions", t);

    for (label, e) in [
        ("evaluate 2+3*4", "2+3*4"),
        ("evaluate 1/3 (approximate, two passes)", "1/3"),
        ("evaluate 60 mph to km/h", "60 mph to km/h"),
    ] {
        let t: Vec<f64> = (0..3000)
            .map(|_| {
                let a = Instant::now();
                let _ = evaluate(e, &ctx);
                a.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        report(label, t);
    }

    // A 200-line sheet: 100 named values, lines that use them, and plain arithmetic.
    let mut lines: Vec<String> = Vec::new();
    for i in 0..60 {
        lines.push(format!("item{i} = {} * 3 + 2", i + 1));
    }
    for i in 0..60 {
        lines.push(format!("item{i} + item{} * 2", (i + 1) % 60));
    }
    for i in 0..40 {
        lines.push(format!("Lunch {i}: {} + 12.5", i * 3));
    }
    lines.push("sum".into());
    for i in 0..39 {
        lines.push(format!("{i} km to miles"));
    }
    assert_eq!(lines.len(), 200);
    let doc = lines.join("\n");
    let mut pad = Notepad::new(ctx.clone());
    let a = Instant::now();
    let n = pad.set_text(&doc);
    println!(
        "notepad: first evaluation of 200 lines {:.2} ms ({n} lines evaluated)",
        a.elapsed().as_secs_f64() * 1e3
    );
    let mut full = Vec::new();
    for _ in 0..30 {
        let mut p = Notepad::new(ctx.clone());
        let a = Instant::now();
        p.set_text(&doc);
        full.push(a.elapsed().as_secs_f64() * 1e3);
    }
    report("notepad: 200 lines from scratch", full);

    let edits: [(usize, &str); 4] = [
        (199, "5 km to miles"),
        (150, "Lunch 9: 99 + 1"),
        (70, "item10 + item11 * 3"),
        (5, "item5 = 7 * 3 + 2"),
    ];
    for (idx, text) in edits {
        let mut t = Vec::new();
        let mut evaluated = 0;
        for k in 0..200 {
            let s = format!("{text}{}", if k % 2 == 0 { "" } else { " + 1" });
            let a = Instant::now();
            evaluated = pad.edit_line(idx, &s);
            t.push(a.elapsed().as_secs_f64() * 1e3);
        }
        report(
            &format!("notepad: edit line {idx} ({evaluated} lines re-evaluated)"),
            t,
        );
    }
    // Typing at the head of a name used by lines below: item0 feeds one line.
    let mut t = Vec::new();
    let mut evaluated = 0;
    for k in 0..200 {
        let a = Instant::now();
        evaluated = pad.edit_line(0, &format!("item0 = {k} * 3 + 2"));
        t.push(a.elapsed().as_secs_f64() * 1e3);
    }
    report(
        &format!("notepad: edit line 0, used below ({evaluated} lines)"),
        t,
    );

    let mut t = Vec::new();
    for _ in 0..50 {
        let a = Instant::now();
        let _ = sample("sin(x)/x + x^2", (-10.0, 10.0), 500, &ctx);
        t.push(a.elapsed().as_secs_f64() * 1e3);
    }
    report("sample 500 points, compiled", t);
    let mut t = Vec::new();
    for _ in 0..10 {
        let a = Instant::now();
        let _ = sample("x + 10%", (-10.0, 10.0), 500, &ctx);
        t.push(a.elapsed().as_secs_f64() * 1e3);
    }
    report("sample 500 points, through the engine", t);
    println!("rss at end: {} kB", rss_kb());
}
