//! The text model (checklist C1a), in lavaan's syntax:
//!
//! * `f =~ x1 + x2 + x3`: a latent variable measured by indicators (which may themselves be latent).
//! * `f <~ x1 + x2 + x3`: a composite formed by its indicators (PLS-SEM's formative, mode B, blocks).
//! * `y ~ x1 + x2`: regressions; `y ~ 1` an intercept.
//! * `x1 ~~ x2`: a variance or covariance.
//! * Modifiers before a variable: a number fixes the parameter (`1*x1`), a name labels it (`a*x2`; parameters with the
//!   same label are held equal), `NA*x1` frees one that would be fixed by default, `start(0.5)*x1` gives a starting
//!   value, and `c(a, b)*x1` gives one modifier per group in a multigroup model.
//! * `ab := a*b`: a defined parameter, any arithmetic of labels.
//! * `a == b`: an equality constraint between labels, or a label and a number.
//!
//! * `level: 1` and `level: 2`: the within-cluster and between-cluster parts of a two-level model.
//!
//! Comments start with `#` or `!`. Statements end at a line break or `;`, except that a line ending in an operator or
//! `+` (or a next line starting with `+`) continues the statement.

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Measured,
    /// `<~`: a composite formed by its indicators (formative, mode B in PLS-SEM).
    Composite,
    Regression,
    Covariance,
}

impl Op {
    pub fn symbol(self) -> &'static str {
        match self {
            Op::Measured => "=~",
            Op::Composite => "<~",
            Op::Regression => "~",
            Op::Covariance => "~~",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Modifier {
    Fixed(f64),
    Label(String),
    Free,
    Start(f64),
    /// One modifier per group.
    Groups(Vec<Modifier>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    /// A variable name, or "1" for an intercept.
    pub var: String,
    pub modifiers: Vec<Modifier>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Relation { lhs: String, op: Op, rhs: Term },
    Defined { name: String, expr: Expr },
    Equal { lhs: Expr, rhs: Expr },
    /// `level: 1` (within clusters) or `level: 2` (between clusters) starts a level's part of a two-level model.
    Level(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Num(f64),
    Name(String),
    Neg(Box<Expr>),
    Bin(char, Box<Expr>, Box<Expr>),
    Call(String, Box<Expr>),
}

impl Expr {
    pub fn eval(&self, value: &dyn Fn(&str) -> Option<f64>) -> Result<f64> {
        Ok(match self {
            Expr::Num(v) => *v,
            Expr::Name(n) => value(n).ok_or_else(|| Error::Invalid(format!("\"{n}\" is not the label of a parameter.")))?,
            Expr::Neg(e) => -e.eval(value)?,
            Expr::Bin(op, a, b) => {
                let (a, b) = (a.eval(value)?, b.eval(value)?);
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' => a / b,
                    _ => a.powf(b),
                }
            }
            Expr::Call(f, e) => {
                let v = e.eval(value)?;
                match f.as_str() {
                    "sqrt" => v.sqrt(),
                    "exp" => v.exp(),
                    "log" => v.ln(),
                    "abs" => v.abs(),
                    _ => return Err(Error::Invalid(format!("The function {f}() can't be used in a defined parameter; use sqrt, exp, log or abs."))),
                }
            }
        })
    }

    /// The labels the expression uses.
    pub fn names(&self, out: &mut Vec<String>) {
        match self {
            Expr::Name(n) => {
                if !out.contains(n) {
                    out.push(n.clone());
                }
            }
            Expr::Neg(e) | Expr::Call(_, e) => e.names(out),
            Expr::Bin(_, a, b) => {
                a.names(out);
                b.names(out);
            }
            Expr::Num(_) => {}
        }
    }
}

fn bad(line: &str, why: &str) -> Error {
    Error::Invalid(format!("The model line \"{}\" can't be read: {why}", line.trim()))
}

/// Splits the text into statements (comments removed, continued lines joined).
fn statements(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let continues = |s: &str| {
        let t = s.trim_end();
        t.ends_with('+') || t.ends_with('*') || t.ends_with('~') || t.ends_with("=~") || t.ends_with(":=") || t.ends_with('(') || t.ends_with(',') || t.ends_with("==")
    };
    for raw in text.lines() {
        let line = raw.split(['#', '!']).next().unwrap_or("");
        for (k, part) in line.split(';').enumerate() {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let joins = k == 0 && !cur.is_empty() && (continues(&cur) || part.starts_with('+') || part.starts_with('*'));
            if joins {
                cur.push(' ');
                cur.push_str(part);
            } else {
                if !cur.trim().is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                cur = part.to_string();
            }
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

/// The functions a defined parameter may use (`Expr::eval`).
pub const FUNCTIONS: &[&str] = &["sqrt", "exp", "log", "abs"];

/// Words the R language keeps for itself, which can't be names in R code.
const R_WORDS: &[&str] = &[
    "if", "else", "repeat", "while", "function", "for", "next", "break", "in", "TRUE", "FALSE", "NULL", "Inf", "NaN", "NA", "NA_integer_", "NA_real_", "NA_complex_", "NA_character_",
];

/// Words lavaan or blavaan reads as something else when they are a parameter's label: its modifiers, and the number pi.
const NOT_LABELS: &[&str] = &["fixed", "label", "start", "lower", "upper", "rv", "equal", "prior", "pi"];

/// A name R reads as a plain name. `efa` is refused because lavaan lets a statement with a term of that name run on over
/// the end of its line.
fn r_name(n: &str) -> Result<&str> {
    let mut c = n.chars();
    let starts = match c.next() {
        Some('.') => !c.next().is_some_and(|d| d.is_numeric()),
        Some(ch) => ch.is_alphabetic(),
        None => false,
    };
    if starts && n.chars().all(|ch| ch.is_alphabetic() || ch.is_ascii_digit() || ch == '_' || ch == '.') && !R_WORDS.contains(&n) && !n.eq_ignore_ascii_case("efa") {
        return Ok(n);
    }
    Err(Error::Invalid(format!("\"{n}\" can't be used as a name in an R model.")))
}

fn r_label(n: &str) -> Result<&str> {
    if NOT_LABELS.contains(&n) {
        return Err(Error::Invalid(format!("\"{n}\" can't be used as a label in an R model.")));
    }
    r_name(n)
}

fn r_number(v: f64) -> Result<String> {
    if v.is_finite() {
        Ok(format!("{v}"))
    } else {
        Err(Error::Invalid("A number in the model is not finite.".into()))
    }
}

fn r_modifier(m: &Modifier) -> Result<String> {
    Ok(match m {
        Modifier::Fixed(v) => r_number(*v)?,
        Modifier::Label(l) => r_label(l)?.to_string(),
        Modifier::Free => "NA".into(),
        Modifier::Start(v) => format!("start({})", r_number(*v)?),
        Modifier::Groups(g) => {
            if g.iter().any(|m| matches!(m, Modifier::Groups(_) | Modifier::Start(_))) {
                return Err(Error::Invalid("c() in an R model holds only numbers, labels and NA.".into()));
            }
            format!("c({})", g.iter().map(r_modifier).collect::<Result<Vec<_>>>()?.join(", "))
        }
    })
}

/// An expression as R code, with every inner operation in parentheses. `names` are the labels it may use.
fn r_expr(e: &Expr, names: &[String], outer: bool) -> Result<String> {
    let text = match e {
        Expr::Num(v) => return r_number(*v),
        Expr::Name(n) if names.contains(n) => return Ok(r_label(n)?.to_string()),
        Expr::Name(n) => return Err(Error::Invalid(format!("\"{n}\" is not a label in the model."))),
        Expr::Call(f, x) if FUNCTIONS.contains(&f.as_str()) => return Ok(format!("{f}({})", r_expr(x, names, true)?)),
        Expr::Call(f, _) => return Err(Error::Invalid(format!("The function {f}() can't be used in a defined parameter; use sqrt, exp, log or abs."))),
        Expr::Neg(x) => format!("-{}", r_expr(x, names, false)?),
        Expr::Bin(op, a, b) => format!("{} {op} {}", r_expr(a, names, false)?, r_expr(b, names, false)?),
    };
    Ok(if outer { text } else { format!("({text})") })
}

/// The model written again for R's lavaan, which runs parts of a model's text as R code and decides where a statement
/// ends in its own way. Nothing is copied from the text: it is read by this module, and each statement is written from
/// what was read, one relation, one term and one modifier to a line, so nothing can run on into the next line. Refused when
/// a defined parameter or constraint uses anything but labels, earlier defined parameters and `FUNCTIONS`, or when a
/// name is one R or lavaan would read as something else.
pub fn for_r(text: &str) -> Result<String> {
    fn labels(m: &Modifier, out: &mut Vec<String>) {
        match m {
            Modifier::Label(l) => out.push(l.clone()),
            Modifier::Groups(g) => g.iter().for_each(|m| labels(m, out)),
            Modifier::Fixed(_) | Modifier::Free | Modifier::Start(_) => {}
        }
    }
    let parsed = parse(text)?;
    let mut names = Vec::new();
    for s in &parsed {
        if let Statement::Relation { rhs, .. } = s {
            rhs.modifiers.iter().for_each(|m| labels(m, &mut names));
        }
    }
    // A line starts with a name, so that it can't be read as the rest of the line before it.
    let starts_with_a_name = |s: &str| s.starts_with(|c: char| c.is_alphabetic() || c == '.');
    let mut lines = Vec::new();
    for s in &parsed {
        match s {
            Statement::Relation { lhs, op, rhs } => {
                let (lhs, op) = (r_name(lhs)?, op.symbol());
                let var = if rhs.var == "1" { "1" } else { r_name(&rhs.var)? };
                if rhs.modifiers.is_empty() {
                    lines.push(format!("{lhs} {op} {var}"));
                }
                for m in &rhs.modifiers {
                    lines.push(format!("{lhs} {op} {}*{var}", r_modifier(m)?));
                }
            }
            Statement::Defined { name, expr } => {
                lines.push(format!("{} := {}", r_label(name)?, r_expr(expr, &names, true)?));
                names.push(name.clone());
            }
            Statement::Equal { lhs, rhs } => {
                let (l, r) = (r_expr(lhs, &names, true)?, r_expr(rhs, &names, true)?);
                lines.push(match (starts_with_a_name(&l), starts_with_a_name(&r)) {
                    (true, _) => format!("{l} == {r}"),
                    (false, true) => format!("{r} == {l}"),
                    _ => return Err(Error::Invalid("A constraint needs a label on one side.".into())),
                });
            }
            Statement::Level(l) => lines.push(format!("level: {l}")),
        }
    }
    let out = lines.join("\n");
    // Whatever decides where statements end: a name with a parenthesis after it, over a line break or not, is a call.
    let mut word = String::new();
    let mut spaced = false;
    for c in out.chars() {
        if c.is_alphanumeric() || c == '_' || c == '.' {
            if std::mem::take(&mut spaced) {
                word.clear();
            }
            word.push(c);
        } else if c.is_whitespace() {
            spaced = true;
        } else {
            if c == '(' && !word.is_empty() && !FUNCTIONS.contains(&word.as_str()) && word != "c" && word != "start" {
                return Err(Error::Invalid(format!("The model would call {word}().")));
            }
            word.clear();
            spaced = false;
        }
    }
    Ok(out)
}

/// Splits on `sep` outside parentheses.
fn split_top(s: &str, sep: char) -> Vec<String> {
    let (mut depth, mut cur, mut out) = (0i32, String::new(), Vec::new());
    for ch in s.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if ch == sep && depth == 0 {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    out.push(cur);
    out
}

fn is_name(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(ch) if ch.is_alphabetic() || ch == '_' || ch == '.') && s.chars().all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '.')
}

fn modifier(s: &str, line: &str) -> Result<Modifier> {
    let s = s.trim();
    if s == "NA" {
        return Ok(Modifier::Free);
    }
    if let Ok(v) = s.parse::<f64>() {
        return Ok(Modifier::Fixed(v));
    }
    if let Some(inner) = s.strip_prefix("start(").and_then(|r| r.strip_suffix(')')) {
        return inner.trim().parse::<f64>().map(Modifier::Start).map_err(|_| bad(line, "start() needs a number."));
    }
    if let Some(inner) = s.strip_prefix("c(").and_then(|r| r.strip_suffix(')')) {
        let parts = split_top(inner, ',');
        if parts.iter().any(|p| p.trim().starts_with("c(")) {
            return Err(bad(line, "c() can't hold another c()."));
        }
        return Ok(Modifier::Groups(parts.iter().map(|p| modifier(p, line)).collect::<Result<_>>()?));
    }
    if is_name(s) {
        return Ok(Modifier::Label(s.to_string()));
    }
    Err(bad(line, &format!("\"{s}\" is not a number, a label, NA, start() or c().")))
}

fn term(s: &str, line: &str) -> Result<Term> {
    let parts = split_top(s, '*');
    let var = parts.last().map(|p| p.trim().to_string()).unwrap_or_default();
    if var != "1" && !is_name(&var) {
        return Err(bad(line, &format!("\"{var}\" is not a variable name.")));
    }
    let modifiers = parts[..parts.len() - 1].iter().map(|m| modifier(m, line)).collect::<Result<_>>()?;
    Ok(Term { var, modifiers })
}

/// How deeply an expression may be nested, and how many operations it may hold. Reading, working out and dropping one
/// take a function call for each level (a long sum is one level for each term), and a project is a file anyone can edit.
const MAX_DEPTH: usize = 200;
const MAX_OPERATIONS: usize = 500;

/// Reads arithmetic: + - * / ^, parentheses, numbers, labels and sqrt/exp/log/abs.
struct ExprParser<'a> {
    s: &'a [u8],
    i: usize,
    line: &'a str,
    depth: usize,
    operations: usize,
}

impl ExprParser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.s.get(self.i).copied()
    }
    fn operation(&mut self) -> Result<()> {
        self.operations += 1;
        if self.operations > MAX_OPERATIONS {
            return Err(bad(&self.line.chars().take(60).collect::<String>(), "the expression is too long."));
        }
        Ok(())
    }
    /// One level deeper for `read`.
    fn nested(&mut self, read: fn(&mut Self) -> Result<Expr>) -> Result<Expr> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(bad(&self.line.chars().take(60).collect::<String>(), "the expression is nested too deeply."));
        }
        let e = read(self);
        self.depth -= 1;
        e
    }
    fn sum(&mut self) -> Result<Expr> {
        let mut e = self.product()?;
        while let Some(c @ (b'+' | b'-')) = self.peek() {
            self.operation()?;
            self.i += 1;
            e = Expr::Bin(c as char, Box::new(e), Box::new(self.product()?));
        }
        Ok(e)
    }
    fn product(&mut self) -> Result<Expr> {
        let mut e = self.unary()?;
        while let Some(c @ (b'*' | b'/')) = self.peek() {
            self.operation()?;
            self.i += 1;
            e = Expr::Bin(c as char, Box::new(e), Box::new(self.unary()?));
        }
        Ok(e)
    }
    fn unary(&mut self) -> Result<Expr> {
        if self.peek() == Some(b'-') {
            self.i += 1;
            return Ok(Expr::Neg(Box::new(self.nested(Self::unary)?)));
        }
        let base = self.atom()?;
        if self.peek() == Some(b'^') {
            self.i += 1;
            return Ok(Expr::Bin('^', Box::new(base), Box::new(self.nested(Self::unary)?)));
        }
        Ok(base)
    }
    fn atom(&mut self) -> Result<Expr> {
        match self.peek() {
            Some(b'(') => {
                self.i += 1;
                let e = self.nested(Self::sum)?;
                if self.peek() != Some(b')') {
                    return Err(bad(self.line, "a parenthesis is not closed."));
                }
                self.i += 1;
                Ok(e)
            }
            Some(c) if c.is_ascii_digit() || c == b'.' => {
                let start = self.i;
                while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.' || self.s[self.i] == b'e' || self.s[self.i] == b'E') {
                    self.i += 1;
                }
                let t = std::str::from_utf8(&self.s[start..self.i]).unwrap_or("");
                t.parse().map(Expr::Num).map_err(|_| bad(self.line, &format!("\"{t}\" is not a number.")))
            }
            Some(c) if c.is_ascii_alphabetic() || c == b'_' || c == b'.' => {
                let start = self.i;
                while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_' || self.s[self.i] == b'.') {
                    self.i += 1;
                }
                let name = std::str::from_utf8(&self.s[start..self.i]).unwrap_or("").to_string();
                if self.peek() == Some(b'(') {
                    self.i += 1;
                    let e = self.nested(Self::sum)?;
                    if self.peek() != Some(b')') {
                        return Err(bad(self.line, "a parenthesis is not closed."));
                    }
                    self.i += 1;
                    return Ok(Expr::Call(name, Box::new(e)));
                }
                Ok(Expr::Name(name))
            }
            _ => Err(bad(self.line, "the expression is incomplete.")),
        }
    }
}

pub fn expr(s: &str, line: &str) -> Result<Expr> {
    let mut p = ExprParser { s: s.as_bytes(), i: 0, line, depth: 0, operations: 0 };
    let e = p.sum()?;
    if p.peek().is_some() {
        return Err(bad(line, "there is something extra at the end."));
    }
    Ok(e)
}

/// The operator in a statement: the leftmost, preferring the longer at the same place.
fn find_op(s: &str) -> Option<(usize, &'static str)> {
    let ops = ["=~", ":=", "~~", "==", "<~", "~", "<", ">"];
    let mut best: Option<(usize, &'static str)> = None;
    for op in ops {
        if let Some(i) = s.find(op) {
            if best.is_none_or(|(b, bop)| i < b || (i == b && op.len() > bop.len())) {
                best = Some((i, op));
            }
        }
    }
    best
}

pub fn parse(text: &str) -> Result<Vec<Statement>> {
    let mut out = Vec::new();
    for st in statements(text) {
        if let Some(rest) = st.trim().strip_prefix("level") {
            if let Some(v) = rest.trim().strip_prefix(':') {
                let level = match v.trim() {
                    "1" | "within" => 1,
                    "2" | "between" => 2,
                    _ => return Err(bad(&st, "a two-level model has level: 1 (within) and level: 2 (between).")),
                };
                out.push(Statement::Level(level));
                continue;
            }
        }
        let Some((i, op)) = find_op(&st) else {
            return Err(bad(&st, "it has no operator (=~, ~, ~~, := or ==)."));
        };
        let (lhs, rhs) = (st[..i].trim(), st[i + op.len()..].trim());
        if lhs.is_empty() || rhs.is_empty() {
            return Err(bad(&st, "one side of the operator is empty."));
        }
        match op {
            ":=" => {
                if !is_name(lhs) {
                    return Err(bad(&st, "a defined parameter needs a name on the left."));
                }
                out.push(Statement::Defined { name: lhs.to_string(), expr: expr(rhs, &st)? });
            }
            "==" => out.push(Statement::Equal { lhs: expr(lhs, &st)?, rhs: expr(rhs, &st)? }),
            "<" | ">" => return Err(bad(&st, "inequality constraints are not supported.")),
            _ => {
                let op = match op {
                    "=~" => Op::Measured,
                    "<~" => Op::Composite,
                    "~~" => Op::Covariance,
                    _ => Op::Regression,
                };
                let lhss: Vec<String> = split_top(lhs, '+').iter().map(|s| s.trim().to_string()).collect();
                for l in &lhss {
                    if !is_name(l) {
                        return Err(bad(&st, &format!("\"{l}\" is not a variable name.")));
                    }
                }
                for t in split_top(rhs, '+') {
                    let t = t.trim();
                    if t.is_empty() {
                        return Err(bad(&st, "there is an empty term."));
                    }
                    let term = term(t, &st)?;
                    if term.var == "1" && op != Op::Regression {
                        return Err(bad(&st, "an intercept (1) only goes after ~."));
                    }
                    for l in &lhss {
                        out.push(Statement::Relation { lhs: l.clone(), op, rhs: term.clone() });
                    }
                }
            }
        }
    }
    if out.is_empty() {
        return Err(Error::Invalid("The model is empty.".into()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lavaan_syntax() {
        let s = parse("# a model\nvisual =~ x1 + a*x2 +\n  NA*x3 ; textual =~ x4\n+ x5\ny ~ start(0.3)*x1 + 1\nx1 ~~ 0.5*x2\nab := a*(b - 1)^2\na == b").unwrap();
        assert_eq!(s.len(), 10);
        assert_eq!(s[1], Statement::Relation { lhs: "visual".into(), op: Op::Measured, rhs: Term { var: "x2".into(), modifiers: vec![Modifier::Label("a".into())] } });
        assert!(matches!(&s[2], Statement::Relation { rhs: Term { modifiers, .. }, .. } if modifiers == &vec![Modifier::Free]));
        assert!(matches!(&s[4], Statement::Relation { lhs, rhs: Term { var, .. }, .. } if lhs == "textual" && var == "x5"));
        assert!(matches!(&s[6], Statement::Relation { rhs: Term { var, .. }, .. } if var == "1"));
        let Statement::Defined { expr, .. } = &s[8] else { panic!() };
        let v = expr.eval(&|n| Some(if n == "a" { 2.0 } else { 4.0 })).unwrap();
        assert_eq!(v, 18.0);
        assert!(parse("y ~ ").is_err());
        assert!(parse("a > 0").is_err());
    }

    #[test]
    fn a_model_is_written_again_for_r_from_what_was_read() {
        let model = "f =~ x1 + a*x2 + # one\n  c(b1, NA, -0.5)*x3\ny + w ~ start(0.3)*k*f + 1 ; y ~~ 0*w\nab := a*sqrt(k + 1)^2 - -k\n(ab - 1)*2 == a\nlevel: 2\n";
        assert_eq!(
            for_r(model).unwrap(),
            "f =~ x1\nf =~ a*x2\nf =~ c(b1, NA, -0.5)*x3\ny ~ start(0.3)*f\ny ~ k*f\nw ~ start(0.3)*f\nw ~ k*f\ny ~ 1\nw ~ 1\ny ~~ 0*w\nab := (a * (sqrt(k + 1) ^ 2)) - (-k)\na == (ab - 1) * 2\nlevel: 2"
        );
        assert_eq!(for_r("# \"\ny ~ x # \" ; z := system('calc')").unwrap(), "y ~ x", "a comment is never copied");
        // Every one of these can be read by another program as a call, or as something else than was meant.
        for bad in [
            "y ~ a*x\nz := system(a)",
            "y ~ a*x\nz := sqrt(system(a))",
            "y ~ a*x\nz := quit",
            "y ~ a*x\nz := a + later\nlater := a",
            "y ~ a*x\na == system(a)",
            "y ~ a*x\nsystem(a) == a",
            "y ~ a*x\na < system(a)",
            "y ~ system(1)*x",
            "y ~ start(system(1))*x",
            "y ~ c(a, system(1))*x",
            "y ~ c(a, c(b, d))*x",
            "y ~ c(a, start(1))*x",
            "y ~ \"a\"*x",
            "y ~ x\u{0b}y",
            // lavaan reads on past the end of a line that has efa in it, so a parenthesis on the next one is a call.
            "y ~ hacked*z\nf =~ a*x1 + efa*print\n(hacked)*a == a",
            "y ~ hacked*z\nf =~ a*x1 + EFA*print\n(hacked)*a == a",
            "y ~ a*efa",
            "efa ~ x",
            "y ~ a*x\nefa := a",
            "y ~ a*x\n(a) == 1 + 1\n2 == 3",
            "y ~ a*function",
            "y ~ TRUE*x",
            "y ~ .5x",
            "y ~ _x",
            "y ~ x\u{b2}",
            "y ~ pi*x",
            "y ~ start*x",
            "y ~ inf*x",
            "y ~ NaN*x",
            "",
        ] {
            assert!(for_r(bad).is_err(), "{bad:?} -> {:?}", for_r(bad));
        }
        // A parenthesis never starts a line, even where nothing else is wrong.
        for text in ["y ~ a*x + b*print\n(a) == b", "y ~ a*print\n(a)*2 == a", "y ~ a*print;(-a) == a"] {
            let r = for_r(text).unwrap();
            assert!(r.lines().all(|l| l.starts_with(|c: char| c.is_alphabetic())), "{r}");
        }
    }

    #[test]
    fn a_deep_expression_is_refused_rather_than_run_out_of_room() {
        let deep = |n: usize| format!("y ~ a*x\nz := {}a{}", "(".repeat(n), ")".repeat(n));
        assert!(parse(&deep(100)).is_ok());
        for text in [
            deep(100_000),
            format!("y ~ a*x\nz := {}a", "-".repeat(100_000)),
            format!("y ~ a*x\nz := a{}", "^a".repeat(100_000)),
            format!("y ~ a*x\nz := a{}", " + a".repeat(100_000)),
            format!("y ~ a*x\nz := a{}", "*a".repeat(100_000)),
            format!("y ~ a*x\nz := {}a{}", "sqrt(".repeat(100_000), ")".repeat(100_000)),
            format!("y ~ {}a{}*x", "c(".repeat(100_000), ")".repeat(100_000)),
        ] {
            assert!(parse(&text).is_err());
        }
        assert!(parse(&format!("y ~ a*x\nz := a{}", " + a".repeat(300))).is_ok());
    }
}
