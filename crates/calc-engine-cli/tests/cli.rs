use std::io::Write;
use std::process::{Command, Stdio};

fn run(args: &[&str], stdin: Option<&str>) -> (String, String, i32) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_calc-engine"));
    cmd.args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    if let Some(s) = stdin {
        child.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
    }
    drop(child.stdin.take());
    let o = child.wait_with_output().unwrap();
    (
        String::from_utf8(o.stdout).unwrap(),
        String::from_utf8(o.stderr).unwrap(),
        o.status.code().unwrap(),
    )
}

#[test]
fn prints_the_answer() {
    assert_eq!(
        run(&["--plain", "5", "ft", "in", "cm"], None),
        ("152.4 cm\n".into(), String::new(), 0)
    );
    assert_eq!(run(&["--plain", "--degrees", "sin(30)"], None).0, "0.5\n");
    assert_eq!(
        run(&["--today", "2026-12-21", "today + 3 weeks"], None).0,
        "Monday, 11 January 2027\n"
    );
    assert_eq!(
        run(&["--locale", "de-DE", "1234.5 + 0"], None).0,
        "1.234,5\n"
    );
    assert_eq!(
        run(&["--sci", "--plain", "6.022e23 m"], None).0,
        "6.022e23 m\n"
    );
}

#[test]
fn errors_point_at_the_problem_and_exit_1() {
    let (out, err, code) = run(&["3 + foo * 2"], None);
    assert_eq!((out.as_str(), code), ("", 1));
    assert_eq!(
        err,
        "error: unknown identifier 'foo'\n  3 + foo * 2\n      ^^^\n"
    );
}

#[test]
fn rates_come_from_an_ecb_file() {
    let dir = std::env::temp_dir().join(format!("calc-engine-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("rates.xml");
    std::fs::write(
        &f,
        "<Cube time='2026-12-17'><Cube currency='USD' rate='1.25'/></Cube>",
    )
    .unwrap();
    let (out, _, code) = run(
        &["--plain", "--rates", f.to_str().unwrap(), "100 USD to EUR"],
        None,
    );
    assert_eq!((out.as_str(), code), ("80 EUR\n", 0));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn notepad_reads_stdin_and_prints_result_tab_line() {
    let (out, _, code) = run(
        &["--plain", "--notepad", "-"],
        Some("rent = 1200\nrent * 12\nsum\nhello\n2 +\n"),
    );
    assert_eq!(code, 0);
    assert_eq!(
        out,
        "1200\trent = 1200\n14400\trent * 12\n15600\tsum\n\thello\nerror: + needs a value after it\t2 +\n"
    );
}

#[test]
fn plot_prints_tab_separated_samples() {
    let (out, _, _) = run(
        &[
            "--plain", "--plot", "1/x", "--from", "-1", "--to", "1", "--points", "10",
        ],
        None,
    );
    assert_eq!(out.lines().count(), 10);
    let breaks: Vec<usize> = out
        .lines()
        .enumerate()
        .filter(|(_, l)| l.ends_with("break"))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(breaks, [5], "{out}");
}

#[test]
fn bad_arguments_exit_2() {
    assert_eq!(run(&["--nope"], None).2, 2);
    assert_eq!(run(&["--digits", "x", "1"], None).2, 2);
    assert_eq!(run(&[], None).2, 2);
    assert_eq!(run(&["--help"], None).2, 0);
}
