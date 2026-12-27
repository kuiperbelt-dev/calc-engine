# calc-engine

A calculator engine in Rust, with no user interface. It works out:

- expressions with units, percentages, currencies, dates and time ranges
- notepad documents: names, totals, line references, one result a line
- integer (programmer) math at 8 to 64 bits in four bases
- unit conversion from a built-in catalog
- points of a function of `x`, with its roots, extrema and intersections

The math is done by [fend-core](https://crates.io/crates/fend-core); this crate adds the rest.

## Example

```rust
use calc_engine::{Context, Locale, Notepad, Options, evaluate};

let ctx = Context::with_options(Options {
    locale: Locale::en_us(),
    ..Options::default()
});

assert_eq!(evaluate("80 + 15%", &ctx).unwrap().text, "92");
assert_eq!(evaluate("5 ft in cm", &ctx).unwrap().text, "152.4 cm");

let mut pad = Notepad::new(ctx);
pad.set_text("rent = 1200\nrent * 12");
let second = pad.lines().nth(1).unwrap();
assert_eq!(second.answer.as_ref().unwrap().text, "14,400");
```

Currency conversion needs exchange rates. The engine does not download anything: the program passes them in with
`Context::set_rates`.

The [API notes](docs/API.md) cover the rest.

## Use it

It is not on crates.io. Depend on a tagged version:

```toml
[dependencies]
calc-engine = { git = "https://github.com/kuiperbelt-dev/calc-engine", tag = "v0.1.2" }
```

To build a program against a local checkout instead, patch the dependency in a `.cargo/config.toml`, either the
program's own or one in a folder above it. A relative path starts at the folder that holds `.cargo`.

```toml
[patch."https://github.com/kuiperbelt-dev/calc-engine"]
calc-engine = { path = "calc-engine/crates/calc-engine" }
```

Cargo then rewrites the program's `Cargo.lock`. Commit neither the patch nor that change.

## Command line

```sh
cargo run --release -p calc-engine-cli -- '5 ft in cm'
```

[The options](docs/API.md#command-line) include notepad files and plot points.

## License

GPL-3.0-or-later.
