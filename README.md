# calc-engine

A calculator engine in Rust: units, currencies, notepad sheets, graphs. It is a library without a user interface, the math behind [Cairn](https://github.com/kuiperbelt-dev/cosmic-ext-cairn) and the answers in [Sextant](https://github.com/kuiperbelt-dev/cosmic-ext-sextant). It works out:

- expressions with units, percentages, currencies, dates and times
- notepad sheets, where each line has a result and can use the lines above it
- whole-number math at 8 to 64 bits, in hexadecimal, decimal, octal and binary
- unit conversions, from a built-in list
- the points of a function of `x`, with its roots, extrema and intersections

[fend-core](https://crates.io/crates/fend-core) does the arithmetic. This crate adds the rest.

[API](https://github.com/kuiperbelt-dev/calc-engine/blob/main/docs/API.md) · [What's new](https://github.com/kuiperbelt-dev/calc-engine/blob/main/CHANGELOG.md)

## Use it

It's not on crates.io. Depend on a tagged version:

```toml
[dependencies]
calc-engine = { git = "https://github.com/kuiperbelt-dev/calc-engine", tag = "v0.1.5" }
```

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

Or try it in a terminal, from a checkout. [The options](https://github.com/kuiperbelt-dev/calc-engine/blob/main/docs/API.md#command-line) include notepad files and plot points.

```sh
cargo run --release -p calc-engine-cli -- '5 ft in cm'
```

## Known limits

- It never downloads anything. For currencies, your program passes the exchange rates in with `Context::set_rates`.

## Change it along with your program

Put this in a `.cargo/config.toml` in the folder that holds both checkouts:

```toml
[patch."https://github.com/kuiperbelt-dev/calc-engine"]
calc-engine = { path = "calc-engine/crates/calc-engine" }
```

The address has to be the same one your program's `Cargo.toml` uses. Cargo then rewrites the program's `Cargo.lock`. Don't commit that change.

## Feedback and contributing

My code doesn't phone home, so I only know what you tell me. What broke, what's missing, what gets on your nerves? [Send feedback](https://kuiperbelt.dev/feedback/) or open an [issue](https://github.com/kuiperbelt-dev/calc-engine/issues). Tell me if you like something, too.

If you like to tinker, it's all here. Take calc-engine apart, build your own version, send me a pull request.

## License

[GPL-3.0-or-later](https://github.com/kuiperbelt-dev/calc-engine/blob/main/LICENSE).

This project was written with substantial help from AI coding tools, and reviewed and tested by a human.
