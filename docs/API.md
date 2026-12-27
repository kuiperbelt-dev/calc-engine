# API

Crate `calc-engine` (library) and `calc-engine-cli` (the `calc-engine` command). No UI types, no global state:
every value below is plain data, `Send + Sync`, and independent of every other.

## Evaluate

```rust
pub fn evaluate(expr: &str, ctx: &Context) -> Result<Answer, EvalError>
```

One expression against a context. The context is not changed: `x = 5` returns 5 and defines nothing.
Keep a value with `Context::define("rent", "1200")` or use a `Notepad`.

```rust
pub struct Answer {
    pub kind: Kind,               // Number, Quantity, Date, Other
    pub value: Option<f64>,       // the number in `unit`; None for dates and Other
    pub exact: Option<String>,    // "1267650600228229401496703205376", "152.4", "1/3"; None for irrationals
    pub approximate: bool,        // the number is rounded (sqrt(2), pi, 1/3)
    pub unit: Option<String>,     // as fend writes it: "cm", "km / h", "USD", "%"
    pub text: String,             // for display: locale separators, notation, digits
    pub iso_date: Option<String>, // "2027-01-11" for Date answers
    pub rates_date: Option<String>, // set when a currency conversion used the rates
}
impl Answer { pub fn plain_text(&self, options: &Options) -> String } // period decimal point, no grouping
```

`exact` and `value` are independent of display options: `2^100` always carries all 31 digits in `exact`, whatever
the notation. `text` never carries fend's "approx." prefix; use `approximate`.

```rust
pub struct EvalError { pub kind: ErrorKind, pub message: String, pub span: Option<Range<usize>> }
pub enum ErrorKind { NotMath, Syntax, UnknownName, Math, NoRates, Timeout }
```

`span` is a byte range in the expression as the caller wrote it, set for unbalanced parentheses, a dangling
operator, a stray symbol and an unknown name. Other errors (division by zero, mixed units) have no span.
`NotMath` is empty text; a notepad dims it, an answer box shows nothing.

### Context and options

```rust
Context::new() / Context::with_options(Options)
ctx.set_options(Options)        // angle, notation, digits, locale, time limit
ctx.set_rates(Rates)            // none: currency fails with ErrorKind::NoRates
ctx.set_today(y, m, d)          // default: the system clock, local time zone
ctx.define(name, expr) -> Result<Answer, EvalError>
ctx.set_variable(name, Answer) / variable(name) / remove_variable(name) / variable_names()

Options { angle: Radians | Degrees | Gradians, notation: Auto | Plain | Scientific | Engineering,
          digits: usize /* significant, default 10 */, locale: Locale, time_limit: Option<Duration> /* 500 ms */ }
Locale { decimal: char, group: Option<char> }   // en_us(), de_de(), fr_fr(), plain(), from_tag("de-DE"), from_env()
Rates::from_pairs(date, &[("USD", 1.25)]) / Rates::from_ecb_xml(xml)   // units per 1 EUR; the app downloads
```

Numbers are read the way the options' `locale` writes them, so typing back what the app printed gives the same
number: in `de-DE` `2,5` is two and a half and `1.000` is one thousand (a period that is not a thousands
group, `3.14`, is a decimal point). Where `,` groups thousands (`en-US`, plain), a comma must have groups of
three digits after it; `1,5` is a `Syntax` error, never fifteen.

Names are letters, digits and underscores, starting with a letter or underscore, case sensitive. A defined name wins
over a word with a meaning (`today`, `sum`).

Notation `Auto` writes exact numbers with every digit and approximate numbers with `digits` significant digits,
switching to `1.2345e-7` form below 1e-6, and for an approximate number from 1e15 or whenever its integer part
is longer than `digits` (`1/3*1e15` is `3.333333333e14`, never `333333333300000`). Complex results drop rounding
noise: `sqrt(-1)` is `i`. Scientific and Engineering round to `digits` always.

### What the text may contain

Everything fend-core reads (arithmetic, powers, roots, trig, logs, factorial, `mod`, hex and binary, units,
`to`/`in` conversion, currency codes), plus rules this crate adds:

- `$20`, `€5`, `£3`, `¥100`, `300 krone`, `5 dollars` read as currency.
- `today`, `tomorrow`, `yesterday`, `2026-12-21`, `Jan 12 2027`, `Jan 12, 2027`, `12 January 2027` are dates.
  A month and day with no year (`Dec 25`) is a `Syntax` error: the engine does not guess the year.
  `date + 3 weeks`, `+ 2 months`, `- 1 year` land on the calendar date (Jan 31 + 1 month is Feb 28);
  `date - date` is a number of days. `days until <date>` and `days since <date>` count from today, as do `weeks`,
  `months` and `years` (whole calendar months and years). `days between <date> and <date>` (or `to`) counts in
  either order. A weekday before a date is read and not checked: the date decides.
- A percentage typed first and scaled by plain numbers stays a percentage (`20% * 3` is `60%`, `50% / 2` is `25%`); a
  percentage applied to a plain number or quantity, or a name holding one, gives a plain number (`50 * 20%` is 10,
  `100 / 50%` is 200, `rate * 1000` is 50); `10% / 5%` is 2.
- `80 + 15%` is 92 and `200 - 10%` is 180. `20% of 80`, `50 as a % of 200` work.
- `in` means inch when nothing follows it but an operator or `to` (`2 ft + 3 in`, `12 in to ft`); `5 ft in cm`
  converts. `degC` and `degF` are temperature units.
- Angle mode `Degrees` (`Gradians`: 400 to a turn) reads a plain number given to `sin`, `cos`, `tan` as that angle, with or without parentheses
  (`sin(30)`, `sin 30 + cos 60`), and answers `asin`, `acos`, `atan` and `sin^-1(x)` in that unit. An argument with its own
  angle unit (`sin(90°)`, `sin(1 rad)`) is left alone. `sin(x)^2` is `(sin(x))^2` in every mode.
- `at` multiplies and `per` divides (`64 hours at $48/hour`, `38 sq ft at $85 per sq ft`); `sq ft` is `ft^2`;
  `half of X`; `15% off X`; `×`, `÷` and the Unicode minus are read as `*`, `/`, `-`.
- A time range `9:30 to 17:15` (also `until`; past midnight wraps) answers `7 h 45 min`; `value` is in minutes. With `-` the two times are subtracted, larger minus smaller: `17:15 - 9:30` is `7 h 45 min`, `22:00 - 6:00` is `16 h`.
- Currency amounts display with two decimals, rounded half away from zero, unless the amount is whole:
  `2,422.80 USD`, `18,574.80 USD`, `6,400 USD`, `33.33 USD` for `$100 / 3`. Applies to `text` and `plain_text`; `value` and `exact` keep full precision. Forced
  scientific or engineering notation is not rounded to cents. Other numbers keep the `digits` rule.
- Same-currency math (`$5 + $3`, `$85 * 38`, `USD 5`) works without rates; converting between two currencies
  without rates is `ErrorKind::NoRates`.
- An unclosed parenthesis or a dangling operator is an error, not a guess.

## Notepad

```rust
let mut pad = Notepad::new(ctx);
let evaluated: usize = pad.set_text(&document);   // lines evaluated; unchanged head and tail lines are reused
pad.edit_line(index, "rent * 12");                // same, for one line
for line in pad.lines() { /* &LineResult */ }
pad.total() -> Option<Result<Answer, EvalError>>  // sum of every numeric line that is not itself a total
pad.set_context(ctx)                              // new options, rates or date: everything is evaluated again
pad.text(); pad.evaluations();
```

```rust
pub struct LineResult {
    pub text: String, pub kind: LineKind, pub answer: Option<Answer>, pub error: Option<EvalError>,
    pub name: Option<String>,             // the name an assignment defines
    pub math_span: Option<Range<usize>>,  // the part of `text` that was evaluated; dim the rest
    pub is_total: bool,                   // the line is `sum`, `subtotal` or `total`
}
pub enum LineKind { Blank, Heading, Comment, Text, Expression, Assignment, Error }
```

Line rules, top to bottom:

- Blank; `# heading`; `// comment`.
- `Label: expression` ignores the label. `9:30` is not a label (letters and spaces only).
- `name = expression` defines `name` for the lines below it. A later `name = ...` replaces it from there on.
- `above` (also `prev`, `ans`) is the result of the nearest line above with one. `line 3` is line 3's result.
- `sum` and `subtotal` add the numbers above up to the nearest blank line, heading or earlier total line;
  `total` adds every number above except total lines. Mixed units are added by fend (`5 USD + 3 EUR`).
- A line whose result is a percentage counts in `sum`, `subtotal`, `total`, `pad.total()` and `total` used inside a
  line, as that share of the amounts above it that the same sum adds up: `Dinner 86.40`, `tip 18%`, `total` is
  101.952.
  - Each percentage is taken of the amounts, not of other percentages: 100, `tax 7%`, `tip 18%` is 125.
  - It takes away when it is negative (`-10%`) or its label has `discount`, `off`, `coupon`, `rebate` or `savings`.
  - An assignment (`rate = 5%`) and a line with the word `rate` in its label only note a rate: they do not count.
    `line.is_share()` tells the two apart.
  - With no amount above it, it is left out; a sum of nothing but percentages has no result.
  - Below a subtotal, it takes what the next total adds up: for `total` that is every amount above it, for `sum`
    and `subtotal` the amounts since the subtotal.
- A line with words and no math has kind `Text` and no result. Words around math are ignored when the rest
  evaluates: `Dinner 45 + 12` is 57, `lunch: 8 * 3 for the team` is 24, with `math_span` marking what was used.
  Math that fails is `Error` with the reason, including an unknown name next to an operator (`rnet * 12`).

- A word directly before a value, with no operator, never becomes a silent product. Labels apply at the start of a line:
  - `total`, `sum`, `subtotal`, `above`, `prev`, `previous` and `ans` followed by a value are a label and are
    ignored: with `a = 4` on line 1, `total line 1 + 2` is 6, `above 5 + 1` is 6 whatever the line above holds. Alone (`total`) they keep their sum meaning.
  - A defined name or `half` followed by a value, anywhere in the line (`3 x 4`), is an `Error` (`ErrorKind::Syntax`, span on the word):
    `half line 1 / 2`, `a 3`, `half 8`. Write `a * 3` or `half of line 1 / 2`.
  - Deliberate products are unchanged: `3 × $1,150`, `2 ft 3 in`, `38 sq ft at $85 per sq ft`,
    `half of line 5`, `30% of total`, `5 kg`, `a * 3`.

Incremental rule: a line is evaluated again only when its text changed or something it refers to now has a
different value (a name it uses, `above`, `line N`, a sum, `today` on a new day). `set_text` compares the old and
new document from both ends, so inserting or deleting a line in the middle keeps every line outside the changed
region. `evaluations()` and the return value let a test see this.

## Graph sampling

```rust
pub fn sample(expr: &str, range: (f64, f64), n: usize, ctx: &Context) -> Result<Vec<Point>, EvalError>
pub struct Point { pub x: f64, pub y: f64 /* NaN: undefined */, pub break_before: bool }
```

`n` points from `range.0` to `range.1`, both included. `expr` may begin `y =` or `f(x) =`; names defined in the
context are constants; angle mode applies. `break_before` is true when no line should join the previous point to
this one: the function is undefined at either end, jumps, or has a pole (tan(x), 1/x) between them.
Plain arithmetic, powers, the common functions and implicit multiplication run through a built-in compiled
evaluator (microseconds per point); anything else (units, percent, dates) goes through the full engine per point.

## Graph features

```rust
pub fn features(curves: &[(&str, &Context)], range: (f64, f64), n: usize) -> Vec<Feature>
pub struct Feature { pub kind: FeatureKind, pub x: f64, pub y: f64, pub curve: usize, pub other: Option<usize> }
pub enum FeatureKind { Root, Minimum, Maximum, Intersection }
pub fn free_parameters(expr: &str, ctx: &Context) -> Vec<String>
```

`features` finds roots, local extrema and intersections of the functions in `range`, ordered by x. Each function
comes with its own context (names, angle unit) and is sampled `n` times; a sign change between samples is narrowed by bisection, an extremum by golden-section search. A sign
change at a pole (tan(x), 1/x) or a jump (floor(x)) is not reported: the value there does not shrink with the bracket.
A curve that only touches zero (x^2) gives a minimum and a root. Curves that coincide have no intersections. Empty,
unreadable and engine-evaluated functions (units, percent, dates) are skipped and the others keep their index. Curves that touch without crossing and features
narrower than a sample are not found.

`free_parameters` lists the one-letter names other than `x`, `e` and `pi` that `expr` uses and `ctx` does not define,
in order of first use. Define them in the context (`set_variable`) to plot the function.

## Integers (programmer math)

```rust
let word = Word { size: WordSize::DWord, signed: false };       // Byte, Word, DWord, QWord
evaluate_int(text, word, Base::Dec, ans) -> Result<u64, EvalError>   // the bit pattern
word.number(bits)                     // the number it stands for, signed or not
word.digits(bits, base)               // "00C03FEE", "-1"; hex and binary fill the word
word.grouped(bits, base, thousands)   // "00C0 3FEE", "12,599,278"
word.literal(bits, base)              // "0xC03FEE": text evaluate_int reads back in decimal input
word.flip(bits, index)                // one bit
rebase(text, from, to)                // bare numbers rewritten in another base; 0b becomes 0x in hexadecimal
prefixed(text, base)                  // bare numbers marked 0x, 0o or 0b
```

Every step wraps to the word. A typed number with more bits than the word is an error. `+ - * / mod` (`%`),
`and or xor not` (`& | ~`), `<<`, `>>`, `rol`, `ror`, parentheses and `ans`; binding as in C (`* /` above `+ -`,
above shifts and rotates, then `and`, `xor`, `or`). `/` and `mod` follow the sign setting and truncate toward
zero; the one signed quotient that does not fit wraps. `>>` copies the sign bit in a signed word. A shift by the
width or more gives 0 (-1 for a negative value shifted right); a rotate count wraps around; a negative count is
an error. Bare digits are read in the input base, `0x`, `0o` and `0b` mark their own; with hexadecimal input
`0b` is two digits.

## Converter

```rust
categories() -> &[Category]           // id, name, units: code, name
find_unit("km") -> Option<(&Category, &Unit)>
convert(amount, from, to, &ctx) -> Result<Answer, EvalError>
parse_conversion("250 USD to EUR") -> Option<Conversion>   // category, amount, from, to
Rates::has("USD")
```

`convert` builds an expression and evaluates it, so it agrees with a typed line. `L/100km` is fuel per distance
and converts to and from `km/L` and `mpg`. Currency units need rates for any pair of different codes.

## Command line

```
calc-engine [options] EXPRESSION          prints the answer text; errors on stderr with a caret, exit 1
calc-engine [options] --notepad FILE      "-" is stdin; prints RESULT<TAB>LINE per line
calc-engine [options] --plot EXPR --from A --to B [--points N]   prints X<TAB>Y<TAB>break
options: --plain  --locale TAG  --sci  --eng  --digits N  --degrees  --gradians  --rates ECB.xml  --today YYYY-MM-DD
```

## Not in this version

- Sextant's policy of not answering when the result equals the input (`42`, `pi`) and its bare-amount rule
  (`$100` alone converts to EUR) stay in Sextant's adapter.
- No `next Friday` or `in 3 weeks`, no user functions.
- Date answers are English (fend prints "Monday, 11 January 2027"); `iso_date` is stable.
- Error spans are exact for syntax errors and unknown names, whole-expression otherwise.
- `today` follows the local time zone of the process; a context can fix it.
