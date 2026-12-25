//! Fixed-width integer math: what a programmer calculator works out. Values are bit patterns held in a `u64`,
//! wrapped to the word size after every step; `Word::signed` decides how they are read, divided and shifted right.

use crate::error::{ErrorKind, EvalError};

/// How many bits a value holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WordSize {
    Byte,
    Word,
    DWord,
    #[default]
    QWord,
}

impl WordSize {
    pub fn bits(self) -> u32 {
        match self {
            WordSize::Byte => 8,
            WordSize::Word => 16,
            WordSize::DWord => 32,
            WordSize::QWord => 64,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Base {
    Hex,
    #[default]
    Dec,
    Oct,
    Bin,
}

impl Base {
    pub fn radix(self) -> u32 {
        match self {
            Base::Hex => 16,
            Base::Dec => 10,
            Base::Oct => 8,
            Base::Bin => 2,
        }
    }

    /// What marks a number as written in this base; decimal has no mark.
    pub fn prefix(self) -> &'static str {
        match self {
            Base::Hex => "0x",
            Base::Dec => "",
            Base::Oct => "0o",
            Base::Bin => "0b",
        }
    }

    /// Digits in one written group.
    fn group(self) -> usize {
        match self {
            Base::Hex | Base::Bin => 4,
            Base::Dec | Base::Oct => 3,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Base::Hex => "hexadecimal",
            Base::Dec => "decimal",
            Base::Oct => "octal",
            Base::Bin => "binary",
        }
    }
}

/// A word size and whether its top bit is a sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Word {
    pub size: WordSize,
    pub signed: bool,
}

impl Word {
    /// Every bit of the word set.
    pub fn mask(self) -> u64 {
        u64::MAX >> (64 - self.size.bits())
    }

    /// The number a bit pattern stands for.
    pub fn number(self, bits: u64) -> i128 {
        let bits = bits & self.mask();
        let width = self.size.bits();
        if self.signed && bits >> (width - 1) == 1 {
            i128::from(bits) - (1i128 << width)
        } else {
            i128::from(bits)
        }
    }

    /// The pattern with bit `index` (0 the lowest) flipped. A bit outside the word changes nothing.
    pub fn flip(self, bits: u64, index: u32) -> u64 {
        if index >= self.size.bits() {
            return bits & self.mask();
        }
        (bits ^ (1u64 << index)) & self.mask()
    }

    /// The value in a base without grouping. Hex and binary fill the whole word; decimal follows the sign.
    pub fn digits(self, bits: u64, base: Base) -> String {
        let bits = bits & self.mask();
        let width = self.size.bits() as usize;
        match base {
            Base::Hex => format!("{bits:0w$X}", w = width / 4),
            Base::Dec => self.number(bits).to_string(),
            Base::Oct => format!("{bits:o}"),
            Base::Bin => format!("{bits:0width$b}"),
        }
    }

    /// `digits` in groups: hex and binary by four, octal by three, decimal by three with `thousands` (none
    /// leaves decimal ungrouped).
    pub fn grouped(self, bits: u64, base: Base, thousands: Option<char>) -> String {
        let text = self.digits(bits, base);
        let separator = match base {
            Base::Dec => match thousands {
                Some(c) => c,
                None => return text,
            },
            _ => ' ',
        };
        let (sign, digits) = match text.strip_prefix('-') {
            Some(d) => ("-", d),
            None => ("", text.as_str()),
        };
        let n = base.group();
        let mut out = String::from(sign);
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(n) {
                out.push(separator);
            }
            out.push(c);
        }
        out
    }

    /// The value as text with its base's prefix, without padding. `evaluate_int` reads it back in decimal input;
    /// `rebase` from decimal makes it read the same in another input base.
    pub fn literal(self, bits: u64, base: Base) -> String {
        let bits = bits & self.mask();
        match base {
            Base::Dec => self.number(bits).to_string(),
            Base::Hex => format!("0x{bits:X}"),
            Base::Oct => format!("0o{bits:o}"),
            Base::Bin => format!("0b{bits:b}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    And,
    Or,
    Xor,
    Not,
    Shl,
    Shr,
    Rol,
    Ror,
    Open,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tok {
    Value(u64),
    Ans,
    Op(Op),
}

fn syntax(message: impl Into<String>, span: std::ops::Range<usize>) -> EvalError {
    EvalError::new(ErrorKind::Syntax, message, Some(span))
}

fn math(message: impl Into<String>) -> EvalError {
    EvalError::new(ErrorKind::Math, message, None)
}

fn keyword(word: &str) -> Option<Tok> {
    Some(Tok::Op(match word.to_ascii_lowercase().as_str() {
        "and" => Op::And,
        "or" => Op::Or,
        "xor" => Op::Xor,
        "not" => Op::Not,
        "rol" => Op::Rol,
        "ror" => Op::Ror,
        "mod" => Op::Mod,
        "ans" => return Some(Tok::Ans),
        _ => return None,
    }))
}

/// Splits a run of letters, digits and underscores into the digits and the base they are written in. In
/// hexadecimal input `0b` is two digits, not a prefix.
fn split_prefix(word: &str, input: Base) -> (&str, Base) {
    let lower = word.get(..2).map(str::to_ascii_lowercase);
    match lower.as_deref() {
        Some("0x") => (&word[2..], Base::Hex),
        Some("0o") => (&word[2..], Base::Oct),
        Some("0b") if input != Base::Hex => (&word[2..], Base::Bin),
        _ => (word, input),
    }
}

fn parse_digits(digits: &str, base: Base) -> Option<Result<u128, ()>> {
    let clean: String = digits.chars().filter(|c| *c != '_').collect();
    if clean.is_empty() || !clean.chars().all(|c| c.is_digit(base.radix())) {
        return None;
    }
    Some(u128::from_str_radix(&clean, base.radix()).map_err(|_| ()))
}

/// Runs of word characters, with their byte positions.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn tokens(
    text: &str,
    word: Word,
    input: Base,
) -> Result<Vec<(Tok, std::ops::Range<usize>)>, EvalError> {
    let mut out = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if is_word_char(c) {
            let mut end = at + c.len_utf8();
            while let Some(&(i, n)) = chars.peek() {
                if !is_word_char(n) {
                    break;
                }
                end = i + n.len_utf8();
                chars.next();
            }
            let run = &text[at..end];
            let tok = match keyword(run) {
                Some(t) => t,
                None => {
                    let (digits, base) = split_prefix(run, input);
                    match parse_digits(digits, base) {
                        Some(Ok(v)) if v <= u128::from(word.mask()) => Tok::Value(v as u64),
                        Some(_) => {
                            return Err(math(format!(
                                "{run} does not fit in {} bits",
                                word.size.bits()
                            )));
                        }
                        None if run.starts_with(|c: char| c.is_ascii_digit()) => {
                            return Err(syntax(
                                format!("{run} is not a {} number", base.name()),
                                at..end,
                            ));
                        }
                        None if run.chars().all(|c| c.is_ascii_hexdigit()) => {
                            return Err(syntax(
                                format!("{run} is a hexadecimal number; write 0x{run}"),
                                at..end,
                            ));
                        }
                        None => {
                            return Err(EvalError::new(
                                ErrorKind::UnknownName,
                                format!("unknown name {run}"),
                                Some(at..end),
                            ));
                        }
                    }
                }
            };
            out.push((tok, at..end));
            continue;
        }
        let mut double = |second: char| {
            let found = chars.peek().is_some_and(|&(_, n)| n == second);
            if found {
                chars.next();
            }
            found
        };
        let op = match c {
            '+' => Op::Add,
            '-' | '\u{2212}' => Op::Sub,
            '*' | '\u{d7}' => Op::Mul,
            '/' | '\u{f7}' => Op::Div,
            '%' => Op::Mod,
            '&' => Op::And,
            '|' => Op::Or,
            '~' => Op::Not,
            '(' => Op::Open,
            ')' => Op::Close,
            '<' if double('<') => Op::Shl,
            '>' if double('>') => Op::Shr,
            '^' => return Err(syntax("use xor", at..at + 1)),
            '.' | ',' => return Err(syntax("whole numbers only", at..at + c.len_utf8())),
            _ => return Err(syntax(format!("unexpected {c}"), at..at + c.len_utf8())),
        };
        let len = if matches!(op, Op::Shl | Op::Shr) {
            2
        } else {
            c.len_utf8()
        };
        out.push((Tok::Op(op), at..at + len));
    }
    Ok(out)
}

/// How tightly an infix operator binds, as in C.
fn precedence(op: Op) -> Option<u8> {
    Some(match op {
        Op::Or => 1,
        Op::Xor => 2,
        Op::And => 3,
        Op::Shl | Op::Shr | Op::Rol | Op::Ror => 4,
        Op::Add | Op::Sub => 5,
        Op::Mul | Op::Div | Op::Mod => 6,
        Op::Not | Op::Open | Op::Close => return None,
    })
}

fn apply(op: Op, a: u64, b: u64, word: Word) -> Result<u64, EvalError> {
    let width = word.size.bits();
    // A shift or rotate count is the right side read as the word reads it.
    let count = || {
        let n = word.number(b);
        u64::try_from(n).map_err(|_| math("a shift count cannot be negative"))
    };
    let out = match op {
        Op::Add => a.wrapping_add(b),
        Op::Sub => a.wrapping_sub(b),
        Op::Mul => a.wrapping_mul(b),
        Op::Div | Op::Mod => {
            let (x, y) = (word.number(a), word.number(b));
            if y == 0 {
                return Err(math("division by zero"));
            }
            // i128 holds every quotient; the one that does not fit the word wraps below.
            (if op == Op::Div { x / y } else { x % y }) as u64
        }
        Op::And => a & b,
        Op::Or => a | b,
        Op::Xor => a ^ b,
        Op::Shl => match count()? {
            n if n < u64::from(width) => a << n,
            _ => 0,
        },
        Op::Shr => {
            let n = count()?.min(127) as u32;
            (word.number(a) >> n) as u64
        }
        Op::Rol | Op::Ror => {
            let n = (count()? % u64::from(width)) as u32;
            let left = if op == Op::Rol {
                n
            } else {
                (width - n) % width
            };
            if left == 0 {
                a
            } else {
                (a << left) | (a >> (width - left))
            }
        }
        Op::Not | Op::Open | Op::Close => unreachable!("not an infix operator"),
    };
    Ok(out & word.mask())
}

/// Deepest nesting of parentheses and prefix operators.
const MAX_DEPTH: usize = 200;

struct Parser<'a> {
    toks: &'a [(Tok, std::ops::Range<usize>)],
    at: usize,
    end: usize,
    word: Word,
    ans: Option<u64>,
    depth: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<Tok> {
        self.toks.get(self.at).map(|t| t.0)
    }

    fn span(&self) -> std::ops::Range<usize> {
        self.toks
            .get(self.at)
            .map_or(self.end..self.end, |t| t.1.clone())
    }

    fn expr(&mut self, min: u8) -> Result<u64, EvalError> {
        let mut left = self.value()?;
        while let Some(Tok::Op(op)) = self.peek() {
            let Some(p) = precedence(op).filter(|p| *p >= min) else {
                break;
            };
            self.at += 1;
            let right = self.expr(p + 1)?;
            left = apply(op, left, right, self.word)?;
        }
        Ok(left)
    }

    fn value(&mut self) -> Result<u64, EvalError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(syntax("nested too deeply", self.span()));
        }
        let span = self.span();
        let tok = self.peek();
        self.at += 1;
        let v = match tok {
            Some(Tok::Value(v)) => v,
            Some(Tok::Ans) => {
                self.ans.ok_or_else(|| {
                    EvalError::new(ErrorKind::UnknownName, "no answer yet", Some(span))
                })? & self.word.mask()
            }
            Some(Tok::Op(Op::Sub)) => self.value()?.wrapping_neg() & self.word.mask(),
            Some(Tok::Op(Op::Add)) => self.value()?,
            Some(Tok::Op(Op::Not)) => !self.value()? & self.word.mask(),
            Some(Tok::Op(Op::Open)) => {
                let inner = self.expr(1)?;
                if self.peek() != Some(Tok::Op(Op::Close)) {
                    return Err(syntax("missing )", span));
                }
                self.at += 1;
                inner
            }
            _ => return Err(syntax("a value is missing", span)),
        };
        self.depth -= 1;
        Ok(v)
    }
}

/// Works out `text` in `word`. Bare numbers are read in `input`; `0x`, `0o` and `0b` mark their own base.
/// `ans` is the value the word `ans` stands for.
pub fn evaluate_int(
    text: &str,
    word: Word,
    input: Base,
    ans: Option<u64>,
) -> Result<u64, EvalError> {
    let toks = tokens(text, word, input)?;
    if toks.is_empty() {
        return Err(EvalError::new(
            ErrorKind::NotMath,
            "nothing to calculate",
            None,
        ));
    }
    let mut p = Parser {
        toks: &toks,
        at: 0,
        end: text.len(),
        word,
        ans,
        depth: 0,
    };
    let v = p.expr(1)?;
    if p.at < toks.len() {
        return Err(syntax("unexpected text", p.span()));
    }
    Ok(v)
}

/// `text` with its bare numbers, read in `from`, written in `to`. Prefixed numbers and words stay, but `0b` numbers
/// become `0x` ones in hexadecimal, where `0b` is two digits.
pub fn rebase(text: &str, from: Base, to: Base) -> String {
    rewrite_numbers(text, |run| match split_prefix(run, from) {
        (digits, base) if digits == run => Some(written(parse_digits(run, base)?.ok()?, to)),
        (digits, Base::Bin) if to == Base::Hex => {
            let v = parse_digits(digits, Base::Bin)?.ok()?;
            Some(format!("0x{}", written(v, Base::Hex)))
        }
        _ => None,
    })
}

/// `text` with its bare numbers marked with the prefix of the base they are read in, so it reads the same
/// whatever the input base. Decimal text is unchanged.
pub fn prefixed(text: &str, from: Base) -> String {
    rewrite_numbers(text, |run| match split_prefix(run, from) {
        (digits, base) if digits == run => {
            let v = parse_digits(run, base)?.ok()?;
            Some(format!("{}{}", from.prefix(), written(v, from)))
        }
        _ => None,
    })
}

fn written(v: u128, base: Base) -> String {
    match base {
        Base::Hex => format!("{v:X}"),
        Base::Dec => v.to_string(),
        Base::Oct => format!("{v:o}"),
        Base::Bin => format!("{v:b}"),
    }
}

/// `text` with each run of word characters that is not a keyword replaced by what `write` makes of it; None keeps it.
fn rewrite_numbers(text: &str, write: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let len = if is_word_char(c) {
            rest.find(|c| !is_word_char(c)).unwrap_or(rest.len())
        } else {
            c.len_utf8()
        };
        let run = &rest[..len];
        let new = if is_word_char(c) && keyword(run).is_none() {
            write(run)
        } else {
            None
        };
        out.push_str(new.as_deref().unwrap_or(run));
        rest = &rest[len..];
    }
    out
}
