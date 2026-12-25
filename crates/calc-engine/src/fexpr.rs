//! A small compiler from text to a function of one variable on f64. It covers what graphing needs
//! (arithmetic, powers, the usual functions, implicit multiplication) and runs a point in well under a microsecond.
//! Anything it does not understand makes `compile` fail, and the caller falls back to the full engine.

use crate::options::Angle;

#[derive(Debug, Clone)]
pub(crate) enum Node {
    Num(f64),
    Var,
    Neg(Box<Node>),
    Bin(char, Box<Node>, Box<Node>),
    Call(Func, Vec<Node>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Func {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sinh,
    Cosh,
    Tanh,
    Exp,
    Ln,
    Log10,
    Log2,
    Sqrt,
    Cbrt,
    Abs,
    Floor,
    Ceil,
    Round,
    Trunc,
    Sign,
    Min,
    Max,
    Atan2,
    Pow,
}

fn func(name: &str, args: usize) -> Option<Func> {
    use Func::*;
    Some(match (name, args) {
        ("sin", 1) => Sin,
        ("cos", 1) => Cos,
        ("tan", 1) => Tan,
        ("asin", 1) => Asin,
        ("acos", 1) => Acos,
        ("atan", 1) => Atan,
        ("sinh", 1) => Sinh,
        ("cosh", 1) => Cosh,
        ("tanh", 1) => Tanh,
        ("exp", 1) => Exp,
        ("ln", 1) => Ln,
        ("log" | "log10", 1) => Log10,
        ("log2", 1) => Log2,
        ("sqrt", 1) => Sqrt,
        ("cbrt", 1) => Cbrt,
        ("abs", 1) => Abs,
        ("floor", 1) => Floor,
        ("ceil", 1) => Ceil,
        ("round", 1) => Round,
        ("trunc", 1) => Trunc,
        ("sign", 1) => Sign,
        ("min", 2) => Min,
        ("max", 2) => Max,
        ("atan2", 2) => Atan2,
        ("pow", 2) => Pow,
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum T {
    Num(f64),
    Id(String),
    Op(char),
}

pub(crate) fn lex(s: &str) -> Option<Vec<T>> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_whitespace() {
            i += 1;
        } else if c[i].is_ascii_digit() || c[i] == '.' {
            let st = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            if i < c.len() && (c[i] == 'e' || c[i] == 'E') {
                let mut j = i + 1;
                if j < c.len() && (c[j] == '+' || c[j] == '-') {
                    j += 1;
                }
                if j < c.len() && c[j].is_ascii_digit() {
                    while j < c.len() && c[j].is_ascii_digit() {
                        j += 1;
                    }
                    i = j;
                }
            }
            out.push(T::Num(c[st..i].iter().collect::<String>().parse().ok()?));
        } else if c[i].is_alphabetic() || c[i] == '_' {
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(T::Id(c[st..i].iter().collect()));
        } else if "+-*/^(),×÷·".contains(c[i]) {
            out.push(T::Op(match c[i] {
                '×' | '·' => '*',
                '÷' => '/',
                o => o,
            }));
            i += 1;
        } else {
            return None;
        }
    }
    Some(out)
}

struct Parser<'a> {
    toks: Vec<T>,
    pos: usize,
    var: &'a str,
    consts: &'a dyn Fn(&str) -> Option<f64>,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&T> {
        self.toks.get(self.pos)
    }

    fn eat(&mut self, op: char) -> bool {
        if self.peek() == Some(&T::Op(op)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expr(&mut self) -> Option<Node> {
        let mut left = self.term()?;
        loop {
            if self.eat('+') {
                left = Node::Bin('+', Box::new(left), Box::new(self.term()?));
            } else if self.eat('-') {
                left = Node::Bin('-', Box::new(left), Box::new(self.term()?));
            } else {
                return Some(left);
            }
        }
    }

    fn starts_atom(&self) -> bool {
        matches!(self.peek(), Some(T::Num(_) | T::Id(_) | T::Op('(')))
    }

    fn term(&mut self) -> Option<Node> {
        let mut left = self.unary()?;
        loop {
            if self.eat('*') {
                left = Node::Bin('*', Box::new(left), Box::new(self.unary()?));
            } else if self.eat('/') {
                left = Node::Bin('/', Box::new(left), Box::new(self.unary()?));
            } else if self.starts_atom() {
                left = Node::Bin('*', Box::new(left), Box::new(self.power()?));
            } else {
                return Some(left);
            }
        }
    }

    fn unary(&mut self) -> Option<Node> {
        if self.eat('-') {
            return Some(Node::Neg(Box::new(self.unary()?)));
        }
        if self.eat('+') {
            return self.unary();
        }
        self.power()
    }

    fn power(&mut self) -> Option<Node> {
        let base = self.atom()?;
        if self.eat('^') {
            // Right associative, and the exponent may carry a sign: 2^-1.
            let exp = self.unary()?;
            return Some(Node::Bin('^', Box::new(base), Box::new(exp)));
        }
        Some(base)
    }

    fn atom(&mut self) -> Option<Node> {
        match self.toks.get(self.pos)?.clone() {
            T::Num(n) => {
                self.pos += 1;
                Some(Node::Num(n))
            }
            T::Op('(') => {
                self.pos += 1;
                let e = self.expr()?;
                self.eat(')').then_some(e)
            }
            T::Id(name) => {
                self.pos += 1;
                if name == self.var {
                    return Some(Node::Var);
                }
                if self.peek() == Some(&T::Op('('))
                    && let Some(f) = (0..=2).find_map(|n| func(&name, n).map(|f| (n, f)))
                {
                    self.pos += 1;
                    let mut args = vec![self.expr()?];
                    while self.eat(',') {
                        args.push(self.expr()?);
                    }
                    if !self.eat(')') {
                        return None;
                    }
                    return (args.len() == f.0).then_some(Node::Call(f.1, args));
                }
                if let Some(f) = func(&name, 1) {
                    // "sin x" without parentheses binds to the next power.
                    let arg = self.power()?;
                    return Some(Node::Call(f, vec![arg]));
                }
                match name.as_str() {
                    "pi" | "π" => Some(Node::Num(std::f64::consts::PI)),
                    "tau" => Some(Node::Num(std::f64::consts::TAU)),
                    "e" => Some(Node::Num(std::f64::consts::E)),
                    _ => (self.consts)(&name).map(Node::Num),
                }
            }
            _ => None,
        }
    }
}

/// Compiles `text` as a function of `var`. `consts` resolves other names to numbers.
pub(crate) fn compile(text: &str, var: &str, consts: &dyn Fn(&str) -> Option<f64>) -> Option<Node> {
    let mut p = Parser {
        toks: lex(text)?,
        pos: 0,
        var,
        consts,
    };
    let node = p.expr()?;
    (p.pos == p.toks.len()).then_some(node)
}

pub(crate) fn eval(n: &Node, x: f64, angle: Angle) -> f64 {
    let to_rad = |v: f64| match angle {
        Angle::Radians => v,
        Angle::Degrees => v.to_radians(),
        Angle::Gradians => v * std::f64::consts::PI / 200.0,
    };
    let from_rad = |v: f64| match angle {
        Angle::Radians => v,
        Angle::Degrees => v.to_degrees(),
        Angle::Gradians => v * 200.0 / std::f64::consts::PI,
    };
    match n {
        Node::Num(v) => *v,
        Node::Var => x,
        Node::Neg(a) => -eval(a, x, angle),
        Node::Bin(op, a, b) => {
            let (a, b) = (eval(a, x, angle), eval(b, x, angle));
            match op {
                '+' => a + b,
                '-' => a - b,
                '*' => a * b,
                '/' => a / b,
                _ => a.powf(b),
            }
        }
        Node::Call(f, args) => {
            let a = eval(&args[0], x, angle);
            let b = args.get(1).map(|n| eval(n, x, angle)).unwrap_or(0.0);
            match f {
                Func::Sin => to_rad(a).sin(),
                Func::Cos => to_rad(a).cos(),
                Func::Tan => to_rad(a).tan(),
                Func::Asin => from_rad(a.asin()),
                Func::Acos => from_rad(a.acos()),
                Func::Atan => from_rad(a.atan()),
                Func::Sinh => a.sinh(),
                Func::Cosh => a.cosh(),
                Func::Tanh => a.tanh(),
                Func::Exp => a.exp(),
                Func::Ln => a.ln(),
                Func::Log10 => a.log10(),
                Func::Log2 => a.log2(),
                Func::Sqrt => a.sqrt(),
                Func::Cbrt => a.cbrt(),
                Func::Abs => a.abs(),
                Func::Floor => a.floor(),
                Func::Ceil => a.ceil(),
                Func::Round => a.round(),
                Func::Trunc => a.trunc(),
                Func::Sign => {
                    if a == 0.0 {
                        0.0
                    } else {
                        a.signum()
                    }
                }
                Func::Min => a.min(b),
                Func::Max => a.max(b),
                Func::Atan2 => from_rad(a.atan2(b)),
                Func::Pow => a.powf(b),
            }
        }
    }
}
