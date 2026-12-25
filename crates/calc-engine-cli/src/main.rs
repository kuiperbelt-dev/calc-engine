//! `calc-engine "expr"` and `calc-engine --notepad FILE`: the engine from scripts.

use std::io::Read;
use std::process::ExitCode;

use calc_engine::{
    Angle, Context, EvalError, LineKind, Locale, Notation, Notepad, Options, Rates, evaluate,
    sample,
};

const HELP: &str = "\
calc-engine [options] EXPRESSION
calc-engine [options] --notepad FILE      ('-' reads standard input)
calc-engine [options] --plot EXPRESSION --from A --to B [--points N]

Options:
  --plain            period decimal point, no digit grouping (default: the environment's locale)
  --locale TAG       de-DE, fr, en-US, ...
  --sci | --eng      scientific or engineering notation
  --digits N         significant digits for approximate results (default 10)
  --degrees          trigonometry in degrees
  --rates FILE       ECB daily feed XML for currency conversion
  --today DATE       fix what 'today' means (YYYY-MM-DD)
  -h, --help
Exit status: 0 on success, 1 when the expression fails, 2 for bad arguments.";

struct Args {
    options: Options,
    rates: Option<String>,
    today: Option<String>,
    notepad: Option<String>,
    plot: bool,
    from: f64,
    to: f64,
    points: usize,
    expr: Vec<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        options: Options {
            locale: Locale::from_env(),
            ..Options::default()
        },
        rates: None,
        today: None,
        notepad: None,
        plot: false,
        from: -10.0,
        to: 10.0,
        points: 21,
        expr: Vec::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => return Err(String::new()),
            "--plain" => a.options.locale = Locale::plain(),
            "--locale" => a.options.locale = Locale::from_tag(&value("--locale")?),
            "--sci" => a.options.notation = Notation::Scientific,
            "--eng" => a.options.notation = Notation::Engineering,
            "--degrees" => a.options.angle = Angle::Degrees,
            "--gradians" => a.options.angle = Angle::Gradians,
            "--digits" => {
                a.options.digits = value("--digits")?
                    .parse()
                    .map_err(|_| "--digits needs a number")?
            }
            "--rates" => a.rates = Some(value("--rates")?),
            "--today" => a.today = Some(value("--today")?),
            "--notepad" => a.notepad = Some(value("--notepad")?),
            "--plot" => {
                a.plot = true;
                a.expr.push(value("--plot")?);
            }
            "--from" => {
                a.from = value("--from")?
                    .parse()
                    .map_err(|_| "--from needs a number")?
            }
            "--to" => a.to = value("--to")?.parse().map_err(|_| "--to needs a number")?,
            "--points" => {
                a.points = value("--points")?
                    .parse()
                    .map_err(|_| "--points needs a number")?
            }
            other if other.starts_with("--") => return Err(format!("unknown option {other}")),
            other => a.expr.push(other.to_string()),
        }
    }
    Ok(a)
}

fn context(a: &Args) -> Result<Context, String> {
    let mut ctx = Context::with_options(a.options.clone());
    if let Some(path) = &a.rates {
        let xml = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        ctx.set_rates(Rates::from_ecb_xml(&xml).ok_or(format!("{path}: not an ECB daily feed"))?);
    }
    if let Some(d) = &a.today {
        let parts: Vec<i32> = d.split('-').filter_map(|p| p.parse().ok()).collect();
        let [y, m, day] = parts[..] else {
            return Err("--today needs YYYY-MM-DD".into());
        };
        ctx.set_today(y, m as u32, day as u32)
            .map_err(|e| e.to_string())?;
    }
    Ok(ctx)
}

fn report(expr: &str, e: &EvalError) {
    eprintln!("error: {}", e.message);
    if let Some(span) = &e.span {
        eprintln!("  {expr}");
        let pad = expr[..span.start].chars().count();
        let width = expr[span.start..span.end].chars().count().max(1);
        eprintln!("  {}{}", " ".repeat(pad), "^".repeat(width));
    }
}

fn main() -> ExitCode {
    let a = match parse_args() {
        Ok(a) => a,
        Err(m) if m.is_empty() => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Err(m) => {
            eprintln!("calc-engine: {m}\n\n{HELP}");
            return ExitCode::from(2);
        }
    };
    let ctx = match context(&a) {
        Ok(c) => c,
        Err(m) => {
            eprintln!("calc-engine: {m}");
            return ExitCode::from(2);
        }
    };
    if let Some(path) = &a.notepad {
        let mut text = String::new();
        let read = if path == "-" {
            std::io::stdin().read_to_string(&mut text).map(|_| ())
        } else {
            std::fs::read_to_string(path).map(|t| text = t)
        };
        if let Err(e) = read {
            eprintln!("calc-engine: {path}: {e}");
            return ExitCode::from(2);
        }
        let mut pad = Notepad::new(ctx);
        pad.set_text(text.strip_suffix('\n').unwrap_or(&text));
        for l in pad.lines() {
            let result = match (&l.answer, &l.error, l.kind) {
                (Some(ans), _, _) => ans.text.clone(),
                (_, Some(e), _) => format!("error: {}", e.message),
                (_, _, LineKind::Error) => "error".into(),
                _ => String::new(),
            };
            println!("{result}\t{}", l.text);
        }
        return ExitCode::SUCCESS;
    }
    let expr = a.expr.join(" ");
    if expr.trim().is_empty() {
        eprintln!("{HELP}");
        return ExitCode::from(2);
    }
    if a.plot {
        return match sample(&expr, (a.from, a.to), a.points, &ctx) {
            Ok(pts) => {
                for p in pts {
                    println!(
                        "{}\t{}\t{}",
                        p.x,
                        p.y,
                        if p.break_before { "break" } else { "" }
                    );
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                report(&expr, &e);
                ExitCode::from(1)
            }
        };
    }
    match evaluate(&expr, &ctx) {
        Ok(ans) => {
            println!("{}", ans.text);
            ExitCode::SUCCESS
        }
        Err(e) => {
            report(&expr, &e);
            ExitCode::from(1)
        }
    }
}
