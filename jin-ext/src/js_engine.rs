//! Sandboxed pure-Rust JavaScript subset interpreter for Jin Agent codemode.
//!
//! Supports:
//! - `const` / `let` / `var` declarations and reassignment (`=`, `+=`, `++`, `--`)
//! - Numeric, boolean, string, template literal (`` `hello ${expr}` ``), `null`, `undefined`
//! - Object literals (with shorthand keys) and array literals
//! - Arithmetic (`+`, `-`, `*`, `/`, `%`), comparisons (`===`, `!==`, `==`, `!=`, `<`, `<=`, `>`, `>=`), logical (`&&`, `||`, `!`)
//! - Property access (`a.b`, `a[i]`, `.length`)
//! - Control flow: `if` / `else`, `for (const x of arr)`, `for (let i = 0; i < n; i++)`, `return`, blocks
//! - Arrow functions (`x => expr`, `(a, b) => { ... }`)
//! - Built-in helpers: `JSON.stringify`, `JSON.parse`, `Object.keys`, `Array.isArray`
//! - Array/string methods: `.map`, `.filter`, `.join`, `.includes`, `.slice`, `.trim`, `.split`, `.toUpperCase`, `.toLowerCase`
//! - Async tool calls: `await tools.<name>(args)` and concurrent `await Promise.all([...])`
//! - Deterministic execution step quota preventing infinite loops or DoS

use crate::error::ExtError;
use async_trait::async_trait;
use futures_util::future::join_all;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

/// Default maximum interpreter evaluation steps per script.
pub const DEFAULT_STEP_LIMIT: usize = 50_000;

/// Trace record produced for each `tools.<name>(...)` invocation inside JS.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolTrace {
    /// Invoked tool name.
    pub tool: String,
    /// True if tool returned successfully.
    pub success: bool,
    /// Output text or error message.
    pub output: String,
    /// Wall elapsed time in milliseconds.
    pub elapsed_ms: u64,
}

/// Final outcome returned by [`evaluate_js`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalOutcome {
    /// True when `Promise.all` dispatched concurrent tool calls.
    pub parallel: bool,
    /// Ordered trace of every tool call executed.
    pub traces: Vec<ToolTrace>,
    /// Script return value (last expression or explicit `return`).
    pub return_value: Value,
    /// Total interpreter steps consumed.
    pub steps: usize,
}

/// Async dispatcher invoked whenever JS evaluates `tools.<name>(args)`.
#[async_trait]
pub trait ToolInvoker: Send + Sync {
    /// Dispatches `tool` with JSON-serialized arguments.
    async fn call(&self, tool: &str, args_json: &str) -> Result<String, String>;
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Str(String),
    Template(Vec<TplPart>),
    Num(f64),
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Dot,
    Comma,
    Colon,
    Semi,
    Arrow,
    Eq,
    PlusEq,
    EqEq,
    EqEqEq,
    BangEq,
    BangEqEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    Plus,
    PlusPlus,
    Minus,
    MinusMinus,
    Star,
    Slash,
    Percent,
    AmpAmp,
    PipePipe,
    Bang,
    Question,
}

#[derive(Debug, Clone, PartialEq)]
enum TplPart {
    Literal(String),
    Expr(String),
}

fn tokenize(src: &str) -> Result<Vec<Tok>, ExtError> {
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() { i += 1; continue; }
        if ch == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' { i += 1; }
            continue;
        }
        if ch == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') { i += 1; }
            i = (i + 2).min(chars.len());
            continue;
        }
        if ch == '"' || ch == '\'' {
            let quote = ch;
            i += 1;
            let mut s = String::new();
            while i < chars.len() && chars[i] != quote {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    match chars[i] {
                        'n' => s.push('\n'),
                        'r' => s.push('\r'),
                        't' => s.push('\t'),
                        '\\' => s.push('\\'),
                        '"' => s.push('"'),
                        '\'' => s.push('\''),
                        other => s.push(other),
                    }
                } else { s.push(chars[i]); }
                i += 1;
            }
            if i >= chars.len() { return Err(ExtError::Codemode("unterminated string literal".to_string())); }
            i += 1;
            out.push(Tok::Str(s));
            continue;
        }
        if ch == '`' {
            i += 1;
            let mut parts = Vec::new();
            let mut buf = String::new();
            while i < chars.len() && chars[i] != '`' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    match chars[i] {
                        'n' => buf.push('\n'),
                        't' => buf.push('\t'),
                        other => buf.push(other),
                    }
                    i += 1;
                    continue;
                }
                if chars[i] == '$' && chars.get(i + 1) == Some(&'{') {
                    if !buf.is_empty() { parts.push(TplPart::Literal(std::mem::take(&mut buf))); }
                    i += 2;
                    let mut depth = 1usize;
                    let mut expr = String::new();
                    while i < chars.len() && depth > 0 {
                        let c = chars[i];
                        if c == '{' { depth += 1; expr.push(c); }
                        else if c == '}' { depth -= 1; if depth > 0 { expr.push(c); } }
                        else { expr.push(c); }
                        i += 1;
                    }
                    parts.push(TplPart::Expr(expr));
                    continue;
                }
                buf.push(chars[i]);
                i += 1;
            }
            if i >= chars.len() { return Err(ExtError::Codemode("unterminated template literal".to_string())); }
            i += 1;
            if !buf.is_empty() { parts.push(TplPart::Literal(buf)); }
            out.push(Tok::Template(parts));
            continue;
        }
        if ch.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') { i += 1; }
            let raw: String = chars[start..i].iter().collect();
            let num = raw.parse::<f64>().map_err(|_| ExtError::Codemode(format!("invalid number literal '{raw}'")))?;
            out.push(Tok::Num(num));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' || ch == '$' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '$') { i += 1; }
            out.push(Tok::Ident(chars[start..i].iter().collect()));
            continue;
        }
        let next = chars.get(i + 1).copied();
        let next2 = chars.get(i + 2).copied();
        match (ch, next, next2) {
            ('=', Some('='), Some('=')) => { out.push(Tok::EqEqEq); i += 3; }
            ('!', Some('='), Some('=')) => { out.push(Tok::BangEqEq); i += 3; }
            ('=', Some('='), _) => { out.push(Tok::EqEq); i += 2; }
            ('!', Some('='), _) => { out.push(Tok::BangEq); i += 2; }
            ('=', Some('>'), _) => { out.push(Tok::Arrow); i += 2; }
            ('+', Some('='), _) => { out.push(Tok::PlusEq); i += 2; }
            ('+', Some('+'), _) => { out.push(Tok::PlusPlus); i += 2; }
            ('-', Some('-'), _) => { out.push(Tok::MinusMinus); i += 2; }
            ('<', Some('='), _) => { out.push(Tok::LtEq); i += 2; }
            ('>', Some('='), _) => { out.push(Tok::GtEq); i += 2; }
            ('&', Some('&'), _) => { out.push(Tok::AmpAmp); i += 2; }
            ('|', Some('|'), _) => { out.push(Tok::PipePipe); i += 2; }
            ('(', _, _) => { out.push(Tok::LParen); i += 1; }
            (')', _, _) => { out.push(Tok::RParen); i += 1; }
            ('{', _, _) => { out.push(Tok::LBrace); i += 1; }
            ('}', _, _) => { out.push(Tok::RBrace); i += 1; }
            ('[', _, _) => { out.push(Tok::LBracket); i += 1; }
            (']', _, _) => { out.push(Tok::RBracket); i += 1; }
            ('.', _, _) => { out.push(Tok::Dot); i += 1; }
            (',', _, _) => { out.push(Tok::Comma); i += 1; }
            (':', _, _) => { out.push(Tok::Colon); i += 1; }
            (';', _, _) => { out.push(Tok::Semi); i += 1; }
            ('=', _, _) => { out.push(Tok::Eq); i += 1; }
            ('<', _, _) => { out.push(Tok::Lt); i += 1; }
            ('>', _, _) => { out.push(Tok::Gt); i += 1; }
            ('+', _, _) => { out.push(Tok::Plus); i += 1; }
            ('-', _, _) => { out.push(Tok::Minus); i += 1; }
            ('*', _, _) => { out.push(Tok::Star); i += 1; }
            ('/', _, _) => { out.push(Tok::Slash); i += 1; }
            ('%', _, _) => { out.push(Tok::Percent); i += 1; }
            ('!', _, _) => { out.push(Tok::Bang); i += 1; }
            ('?', _, _) => { out.push(Tok::Question); i += 1; }
            other => return Err(ExtError::Codemode(format!("unexpected character '{}' in codemode script", other.0))),
        }
    }
    Ok(out)
}

#[derive(Debug, Clone)]
enum Stmt {
    VarDecl { name: String, init: Expr },
    Assign { name: String, op_plus_eq: bool, value: Expr },
    Expr(Expr),
    Return(Option<Expr>),
    Block(Vec<Stmt>),
    If { cond: Expr, then_branch: Box<Stmt>, else_branch: Option<Box<Stmt>> },
    ForOf { var_name: String, iter: Expr, body: Box<Stmt> },
    ForC { init: Option<Box<Stmt>>, cond: Option<Expr>, step: Option<Box<Stmt>>, body: Box<Stmt> },
}

#[derive(Debug, Clone)]
enum Expr {
    Lit(Value),
    Template(Vec<TplPart>),
    Var(String),
    Array(Vec<Expr>),
    Object(Vec<(String, Expr)>),
    Member { target: Box<Expr>, prop: String },
    Index { target: Box<Expr>, index: Box<Expr> },
    Unary { op: UnaryOp, expr: Box<Expr> },
    Binary { op: BinOp, left: Box<Expr>, right: Box<Expr> },
    Ternary { cond: Box<Expr>, then_expr: Box<Expr>, else_expr: Box<Expr> },
    Await(Box<Expr>),
    Arrow { params: Vec<String>, body: ArrowBody },
    Call { callee: Box<Expr>, args: Vec<Expr> },
}

#[derive(Debug, Clone)]
enum ArrowBody {
    Expr(Box<Expr>),
    Block(Vec<Stmt>),
}

#[derive(Debug, Clone, Copy)]
enum UnaryOp { Neg, Not }

#[derive(Debug, Clone, Copy)]
enum BinOp { Add, Sub, Mul, Div, Mod, Eq, Neq, Lt, LtEq, Gt, GtEq, And, Or }

struct Parser {
    tokens: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn new(tokens: Vec<Tok>) -> Self { Self { tokens, pos: 0 } }
    fn peek(&self) -> Option<&Tok> { self.tokens.get(self.pos) }
    fn peek_at(&self, offset: usize) -> Option<&Tok> { self.tokens.get(self.pos + offset) }
    fn next(&mut self) -> Option<Tok> {
        let tok = self.tokens.get(self.pos).cloned();
        if tok.is_some() { self.pos += 1; }
        tok
    }
    fn eat(&mut self, expected: &Tok) -> bool {
        if self.peek() == Some(expected) { self.pos += 1; true } else { false }
    }
    fn expect_tok(&mut self, expected: &Tok, ctx: &str) -> Result<(), ExtError> {
        if self.eat(expected) { Ok(()) } else { Err(ExtError::Codemode(format!("expected {expected:?} {ctx}, got {:?}", self.peek()))) }
    }
    fn expect_ident(&mut self, ctx: &str) -> Result<String, ExtError> {
        match self.next() {
            Some(Tok::Ident(s)) => Ok(s),
            other => Err(ExtError::Codemode(format!("expected identifier {ctx}, got {other:?}"))),
        }
    }
    fn skip_semis(&mut self) { while self.eat(&Tok::Semi) {} }

    fn parse_program(&mut self) -> Result<Vec<Stmt>, ExtError> {
        let mut stmts = Vec::new();
        self.skip_semis();
        while self.peek().is_some() {
            stmts.push(self.parse_stmt()?);
            self.skip_semis();
        }
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, ExtError> {
        if let Some(Tok::Ident(kw)) = self.peek() {
            match kw.as_str() {
                "const" | "let" | "var" => {
                    self.next();
                    let name = self.expect_ident("after variable declaration")?;
                    let init = if self.eat(&Tok::Eq) { self.parse_expr()? } else { Expr::Lit(Value::Null) };
                    self.eat(&Tok::Semi);
                    return Ok(Stmt::VarDecl { name, init });
                }
                "return" => {
                    self.next();
                    let expr = if matches!(self.peek(), None | Some(Tok::Semi) | Some(Tok::RBrace)) { None } else { Some(self.parse_expr()?) };
                    self.eat(&Tok::Semi);
                    return Ok(Stmt::Return(expr));
                }
                "if" => {
                    self.next();
                    self.expect_tok(&Tok::LParen, "after 'if'")?;
                    let cond = self.parse_expr()?;
                    self.expect_tok(&Tok::RParen, "after 'if' condition")?;
                    let then_branch = Box::new(self.parse_stmt()?);
                    let else_branch = if matches!(self.peek(), Some(Tok::Ident(k)) if k == "else") {
                        self.next();
                        Some(Box::new(self.parse_stmt()?))
                    } else { None };
                    return Ok(Stmt::If { cond, then_branch, else_branch });
                }
                "for" => return self.parse_for(),
                _ => {}
            }
        }
        if self.peek() == Some(&Tok::LBrace) { return self.parse_block(); }
        if let Some(Tok::Ident(name)) = self.peek().cloned() {
            match self.peek_at(1) {
                Some(Tok::Eq) => { self.next(); self.next(); let value = self.parse_expr()?; self.eat(&Tok::Semi); return Ok(Stmt::Assign { name, op_plus_eq: false, value }); }
                Some(Tok::PlusEq) => { self.next(); self.next(); let value = self.parse_expr()?; self.eat(&Tok::Semi); return Ok(Stmt::Assign { name, op_plus_eq: true, value }); }
                Some(Tok::PlusPlus) => { self.next(); self.next(); self.eat(&Tok::Semi); return Ok(Stmt::Assign { name, op_plus_eq: true, value: Expr::Lit(Value::from(1)) }); }
                Some(Tok::MinusMinus) => { self.next(); self.next(); self.eat(&Tok::Semi); return Ok(Stmt::Assign { name: name.clone(), op_plus_eq: false, value: Expr::Binary { op: BinOp::Sub, left: Box::new(Expr::Var(name)), right: Box::new(Expr::Lit(Value::from(1))) } }); }
                _ => {}
            }
        }
        let expr = self.parse_expr()?;
        self.eat(&Tok::Semi);
        Ok(Stmt::Expr(expr))
    }

    fn parse_for(&mut self) -> Result<Stmt, ExtError> {
        self.next();
        self.expect_tok(&Tok::LParen, "after 'for'")?;
        let is_var_kw = matches!(self.peek(), Some(Tok::Ident(k)) if matches!(k.as_str(), "const" | "let" | "var"));
        if is_var_kw && matches!(self.peek_at(2), Some(Tok::Ident(k)) if k == "of") {
            self.next();
            let var_name = self.expect_ident("in for..of")?;
            self.next();
            let iter = self.parse_expr()?;
            self.expect_tok(&Tok::RParen, "after for..of header")?;
            return Ok(Stmt::ForOf { var_name, iter, body: Box::new(self.parse_stmt()?) });
        }
        let init = if self.eat(&Tok::Semi) { None } else { Some(Box::new(self.parse_stmt()?)) };
        let cond = if self.eat(&Tok::Semi) { None } else { let c = self.parse_expr()?; self.expect_tok(&Tok::Semi, "after for condition")?; Some(c) };
        let step = if self.peek() == Some(&Tok::RParen) { None } else { Some(Box::new(self.parse_for_step()?)) };
        self.expect_tok(&Tok::RParen, "after for header")?;
        Ok(Stmt::ForC { init, cond, step, body: Box::new(self.parse_stmt()?) })
    }

    fn parse_for_step(&mut self) -> Result<Stmt, ExtError> {
        if let Some(Tok::Ident(name)) = self.peek().cloned() {
            match self.peek_at(1) {
                Some(Tok::PlusPlus) => { self.next(); self.next(); return Ok(Stmt::Assign { name, op_plus_eq: true, value: Expr::Lit(Value::from(1)) }); }
                Some(Tok::MinusMinus) => { self.next(); self.next(); return Ok(Stmt::Assign { name: name.clone(), op_plus_eq: false, value: Expr::Binary { op: BinOp::Sub, left: Box::new(Expr::Var(name)), right: Box::new(Expr::Lit(Value::from(1))) } }); }
                Some(Tok::PlusEq) => { self.next(); self.next(); let value = self.parse_expr()?; return Ok(Stmt::Assign { name, op_plus_eq: true, value }); }
                Some(Tok::Eq) => { self.next(); self.next(); let value = self.parse_expr()?; return Ok(Stmt::Assign { name, op_plus_eq: false, value }); }
                _ => {}
            }
        }
        Ok(Stmt::Expr(self.parse_expr()?))
    }

    fn parse_block(&mut self) -> Result<Stmt, ExtError> {
        self.expect_tok(&Tok::LBrace, "starting block")?;
        let mut stmts = Vec::new();
        self.skip_semis();
        while self.peek() != Some(&Tok::RBrace) {
            if self.peek().is_none() { return Err(ExtError::Codemode("unterminated '{' block".to_string())); }
            stmts.push(self.parse_stmt()?);
            self.skip_semis();
        }
        self.expect_tok(&Tok::RBrace, "closing block")?;
        Ok(Stmt::Block(stmts))
    }

    fn parse_expr(&mut self) -> Result<Expr, ExtError> {
        if let Some(arrow) = self.try_parse_arrow()? { return Ok(arrow); }
        let cond = self.parse_or()?;
        if self.eat(&Tok::Question) {
            let then_expr = self.parse_expr()?;
            self.expect_tok(&Tok::Colon, "in ternary expression")?;
            let else_expr = self.parse_expr()?;
            return Ok(Expr::Ternary { cond: Box::new(cond), then_expr: Box::new(then_expr), else_expr: Box::new(else_expr) });
        }
        Ok(cond)
    }

    fn try_parse_arrow(&mut self) -> Result<Option<Expr>, ExtError> {
        if matches!(self.peek(), Some(Tok::Ident(_))) && self.peek_at(1) == Some(&Tok::Arrow) {
            let param = self.expect_ident("arrow parameter")?;
            self.next();
            return Ok(Some(Expr::Arrow { params: vec![param], body: self.parse_arrow_body()? }));
        }
        if self.peek() == Some(&Tok::LParen) {
            let saved = self.pos;
            self.next();
            let mut params = Vec::new();
            let mut ok = true;
            if self.peek() != Some(&Tok::RParen) {
                loop {
                    match self.next() {
                        Some(Tok::Ident(p)) => params.push(p),
                        _ => { ok = false; break; }
                    }
                    if !self.eat(&Tok::Comma) { break; }
                }
            }
            if ok && self.eat(&Tok::RParen) && self.eat(&Tok::Arrow) {
                return Ok(Some(Expr::Arrow { params, body: self.parse_arrow_body()? }));
            }
            self.pos = saved;
        }
        Ok(None)
    }

    fn parse_arrow_body(&mut self) -> Result<ArrowBody, ExtError> {
        if self.peek() == Some(&Tok::LBrace) {
            let Stmt::Block(stmts) = self.parse_block()? else { return Err(ExtError::Codemode("expected block body".to_string())); };
            Ok(ArrowBody::Block(stmts))
        } else { Ok(ArrowBody::Expr(Box::new(self.parse_expr()?))) }
    }

    fn parse_or(&mut self) -> Result<Expr, ExtError> {
        let mut left = self.parse_and()?;
        while self.eat(&Tok::PipePipe) { left = Expr::Binary { op: BinOp::Or, left: Box::new(left), right: Box::new(self.parse_and()?) }; }
        Ok(left)
    }
    fn parse_and(&mut self) -> Result<Expr, ExtError> {
        let mut left = self.parse_eq()?;
        while self.eat(&Tok::AmpAmp) { left = Expr::Binary { op: BinOp::And, left: Box::new(left), right: Box::new(self.parse_eq()?) }; }
        Ok(left)
    }
    fn parse_eq(&mut self) -> Result<Expr, ExtError> {
        let mut left = self.parse_cmp()?;
        loop {
            let op = match self.peek() { Some(Tok::EqEq | Tok::EqEqEq) => BinOp::Eq, Some(Tok::BangEq | Tok::BangEqEq) => BinOp::Neq, _ => break };
            self.next();
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(self.parse_cmp()?) };
        }
        Ok(left)
    }
    fn parse_cmp(&mut self) -> Result<Expr, ExtError> {
        let mut left = self.parse_add()?;
        loop {
            let op = match self.peek() { Some(Tok::Lt) => BinOp::Lt, Some(Tok::LtEq) => BinOp::LtEq, Some(Tok::Gt) => BinOp::Gt, Some(Tok::GtEq) => BinOp::GtEq, _ => break };
            self.next();
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(self.parse_add()?) };
        }
        Ok(left)
    }
    fn parse_add(&mut self) -> Result<Expr, ExtError> {
        let mut left = self.parse_mul()?;
        loop {
            let op = match self.peek() { Some(Tok::Plus) => BinOp::Add, Some(Tok::Minus) => BinOp::Sub, _ => break };
            self.next();
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(self.parse_mul()?) };
        }
        Ok(left)
    }
    fn parse_mul(&mut self) -> Result<Expr, ExtError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() { Some(Tok::Star) => BinOp::Mul, Some(Tok::Slash) => BinOp::Div, Some(Tok::Percent) => BinOp::Mod, _ => break };
            self.next();
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(self.parse_unary()?) };
        }
        Ok(left)
    }
    fn parse_unary(&mut self) -> Result<Expr, ExtError> {
        if self.eat(&Tok::Bang) { return Ok(Expr::Unary { op: UnaryOp::Not, expr: Box::new(self.parse_unary()?) }); }
        if self.eat(&Tok::Minus) { return Ok(Expr::Unary { op: UnaryOp::Neg, expr: Box::new(self.parse_unary()?) }); }
        if matches!(self.peek(), Some(Tok::Ident(k)) if k == "await") { self.next(); return Ok(Expr::Await(Box::new(self.parse_unary()?))); }
        self.parse_postfix()
    }
    fn parse_postfix(&mut self) -> Result<Expr, ExtError> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.eat(&Tok::Dot) {
                expr = Expr::Member { target: Box::new(expr), prop: self.expect_ident("after '.'")? };
            } else if self.eat(&Tok::LBracket) {
                let index = self.parse_expr()?;
                self.expect_tok(&Tok::RBracket, "closing index")?;
                expr = Expr::Index { target: Box::new(expr), index: Box::new(index) };
            } else if self.eat(&Tok::LParen) {
                let mut args = Vec::new();
                if self.peek() != Some(&Tok::RParen) {
                    loop {
                        args.push(self.parse_expr()?);
                        if !self.eat(&Tok::Comma) || self.peek() == Some(&Tok::RParen) { break; }
                    }
                }
                self.expect_tok(&Tok::RParen, "closing call arguments")?;
                expr = Expr::Call { callee: Box::new(expr), args };
            } else { break; }
        }
        Ok(expr)
    }
    fn parse_primary(&mut self) -> Result<Expr, ExtError> {
        match self.next() {
            Some(Tok::Str(s)) => Ok(Expr::Lit(Value::String(s))),
            Some(Tok::Template(parts)) => Ok(Expr::Template(parts)),
            Some(Tok::Num(n)) => Ok(Expr::Lit(Value::Number(Number::from_f64(n).unwrap_or_else(|| Number::from(0))))),
            Some(Tok::Ident(id)) => match id.as_str() {
                "true" => Ok(Expr::Lit(Value::Bool(true))),
                "false" => Ok(Expr::Lit(Value::Bool(false))),
                "null" | "undefined" => Ok(Expr::Lit(Value::Null)),
                _ => Ok(Expr::Var(id)),
            },
            Some(Tok::LParen) => { let inner = self.parse_expr()?; self.expect_tok(&Tok::RParen, "closing '('")?; Ok(inner) }
            Some(Tok::LBracket) => {
                let mut items = Vec::new();
                if self.peek() != Some(&Tok::RBracket) {
                    loop {
                        items.push(self.parse_expr()?);
                        if !self.eat(&Tok::Comma) || self.peek() == Some(&Tok::RBracket) { break; }
                    }
                }
                self.expect_tok(&Tok::RBracket, "closing '['")?;
                Ok(Expr::Array(items))
            }
            Some(Tok::LBrace) => {
                let mut fields = Vec::new();
                if self.peek() != Some(&Tok::RBrace) {
                    loop {
                        let key = match self.next() {
                            Some(Tok::Ident(k)) | Some(Tok::Str(k)) => k,
                            other => return Err(ExtError::Codemode(format!("expected object key, got {other:?}"))),
                        };
                        let val = if self.eat(&Tok::Colon) { self.parse_expr()? } else { Expr::Var(key.clone()) };
                        fields.push((key, val));
                        if !self.eat(&Tok::Comma) || self.peek() == Some(&Tok::RBrace) { break; }
                    }
                }
                self.expect_tok(&Tok::RBrace, "closing '{'")?;
                Ok(Expr::Object(fields))
            }
            other => Err(ExtError::Codemode(format!("unexpected token {other:?} in expression"))),
        }
    }
}

#[derive(Debug, Clone)]
struct Closure { params: Vec<String>, body: ArrowBody, env: HashMap<String, JsVal> }

#[derive(Debug, Clone)]
enum JsVal { Data(Value), Closure(Closure) }

impl JsVal {
    fn as_json(&self) -> Value { match self { JsVal::Data(v) => v.clone(), JsVal::Closure(_) => Value::Null } }
    fn is_truthy(&self) -> bool {
        match self {
            JsVal::Data(Value::Null) => false,
            JsVal::Data(Value::Bool(b)) => *b,
            JsVal::Data(Value::Number(n)) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
            JsVal::Data(Value::String(s)) => !s.is_empty(),
            _ => true,
        }
    }
    fn to_js_string(&self) -> String {
        match self {
            JsVal::Data(Value::String(s)) => s.clone(),
            JsVal::Data(Value::Null) => "null".to_string(),
            JsVal::Data(Value::Bool(b)) => b.to_string(),
            JsVal::Data(Value::Number(n)) => n.to_string(),
            JsVal::Data(other) => serde_json::to_string(other).unwrap_or_default(),
            JsVal::Closure(_) => "[Function]".to_string(),
        }
    }
    fn as_f64(&self) -> f64 {
        match self {
            JsVal::Data(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
            JsVal::Data(Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
            JsVal::Data(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
            _ => f64::NAN,
        }
    }
}

struct Runtime {
    invoker: Arc<dyn ToolInvoker>,
    traces: Vec<ToolTrace>,
    parallel_used: bool,
    steps: usize,
    step_limit: usize,
}

impl Runtime {
    fn tick(&mut self) -> Result<(), ExtError> {
        self.steps += 1;
        if self.steps > self.step_limit {
            return Err(ExtError::Codemode(format!("codemode execution exceeded step quota ({})", self.step_limit)));
        }
        Ok(())
    }

    async fn exec_block(&mut self, stmts: &[Stmt], env: &mut HashMap<String, JsVal>) -> Result<(Option<JsVal>, JsVal), ExtError> {
        let mut last = JsVal::Data(Value::Null);
        for stmt in stmts {
            let (ret, val) = self.exec_stmt(stmt, env).await?;
            if let Some(r) = ret { return Ok((Some(r.clone()), r)); }
            last = val;
        }
        Ok((None, last))
    }

    async fn exec_stmt(&mut self, stmt: &Stmt, env: &mut HashMap<String, JsVal>) -> Result<(Option<JsVal>, JsVal), ExtError> {
        self.tick()?;
        match stmt {
            Stmt::VarDecl { name, init } => { let v = self.eval_expr(init, env).await?; env.insert(name.clone(), v.clone()); Ok((None, v)) }
            Stmt::Assign { name, op_plus_eq, value } => {
                let rhs = self.eval_expr(value, env).await?;
                let next = if *op_plus_eq { eval_add(&env.get(name).cloned().unwrap_or(JsVal::Data(Value::Null)), &rhs) } else { rhs };
                env.insert(name.clone(), next.clone());
                Ok((None, next))
            }
            Stmt::Expr(e) => Ok((None, self.eval_expr(e, env).await?)),
            Stmt::Return(opt) => {
                let v = match opt { Some(e) => self.eval_expr(e, env).await?, None => JsVal::Data(Value::Null) };
                Ok((Some(v.clone()), v))
            }
            Stmt::Block(stmts) => Box::pin(self.exec_block(stmts, env)).await,
            Stmt::If { cond, then_branch, else_branch } => {
                if self.eval_expr(cond, env).await?.is_truthy() { Box::pin(self.exec_stmt(then_branch, env)).await }
                else if let Some(els) = else_branch { Box::pin(self.exec_stmt(els, env)).await }
                else { Ok((None, JsVal::Data(Value::Null))) }
            }
            Stmt::ForOf { var_name, iter, body } => {
                let JsVal::Data(Value::Array(items)) = self.eval_expr(iter, env).await? else {
                    return Err(ExtError::Codemode("for..of expects array".to_string()));
                };
                let mut last = JsVal::Data(Value::Null);
                for item in items {
                    self.tick()?;
                    env.insert(var_name.clone(), JsVal::Data(item));
                    let (ret, v) = Box::pin(self.exec_stmt(body, env)).await?;
                    if let Some(r) = ret { return Ok((Some(r.clone()), r)); }
                    last = v;
                }
                Ok((None, last))
            }
            Stmt::ForC { init, cond, step, body } => {
                if let Some(i) = init { Box::pin(self.exec_stmt(i, env)).await?; }
                let mut last = JsVal::Data(Value::Null);
                loop {
                    self.tick()?;
                    if let Some(c) = cond { if !self.eval_expr(c, env).await?.is_truthy() { break; } }
                    let (ret, v) = Box::pin(self.exec_stmt(body, env)).await?;
                    if let Some(r) = ret { return Ok((Some(r.clone()), r)); }
                    last = v;
                    if let Some(s) = step { Box::pin(self.exec_stmt(s, env)).await?; }
                }
                Ok((None, last))
            }
        }
    }

    async fn eval_expr(&mut self, expr: &Expr, env: &HashMap<String, JsVal>) -> Result<JsVal, ExtError> {
        self.tick()?;
        match expr {
            Expr::Lit(v) => Ok(JsVal::Data(v.clone())),
            Expr::Template(parts) => {
                let mut out = String::new();
                for part in parts {
                    match part {
                        TplPart::Literal(s) => out.push_str(s),
                        TplPart::Expr(src) => {
                            let toks = tokenize(src)?;
                            let sub = Parser::new(toks).parse_expr()?;
                            out.push_str(&Box::pin(self.eval_expr(&sub, env)).await?.to_js_string());
                        }
                    }
                }
                Ok(JsVal::Data(Value::String(out)))
            }
            Expr::Var(name) => Ok(env.get(name).cloned().unwrap_or(JsVal::Data(Value::Null))),
            Expr::Array(items) => {
                let mut arr = Vec::with_capacity(items.len());
                for item in items { arr.push(Box::pin(self.eval_expr(item, env)).await?.as_json()); }
                Ok(JsVal::Data(Value::Array(arr)))
            }
            Expr::Object(fields) => {
                let mut map = Map::new();
                for (k, v) in fields { map.insert(k.clone(), Box::pin(self.eval_expr(v, env)).await?.as_json()); }
                Ok(JsVal::Data(Value::Object(map)))
            }
            Expr::Member { target, prop } => {
                Ok(match Box::pin(self.eval_expr(target, env)).await? {
                    JsVal::Data(Value::Object(map)) => JsVal::Data(map.get(prop).cloned().unwrap_or(Value::Null)),
                    JsVal::Data(Value::Array(arr)) if prop == "length" => JsVal::Data(Value::from(arr.len())),
                    JsVal::Data(Value::String(s)) if prop == "length" => JsVal::Data(Value::from(s.chars().count())),
                    _ => JsVal::Data(Value::Null),
                })
            }
            Expr::Index { target, index } => {
                let obj = Box::pin(self.eval_expr(target, env)).await?;
                let idx = Box::pin(self.eval_expr(index, env)).await?;
                Ok(match (obj, idx) {
                    (JsVal::Data(Value::Array(arr)), JsVal::Data(Value::Number(n))) => JsVal::Data(arr.get(n.as_u64().unwrap_or(usize::MAX as u64) as usize).cloned().unwrap_or(Value::Null)),
                    (JsVal::Data(Value::Object(map)), JsVal::Data(Value::String(k))) => JsVal::Data(map.get(&k).cloned().unwrap_or(Value::Null)),
                    _ => JsVal::Data(Value::Null),
                })
            }
            Expr::Unary { op, expr } => {
                let v = Box::pin(self.eval_expr(expr, env)).await?;
                Ok(match op { UnaryOp::Not => JsVal::Data(Value::Bool(!v.is_truthy())), UnaryOp::Neg => JsVal::Data(num_val(-v.as_f64())) })
            }
            Expr::Binary { op, left, right } => {
                if matches!(op, BinOp::And) { let l = Box::pin(self.eval_expr(left, env)).await?; return if !l.is_truthy() { Ok(l) } else { Box::pin(self.eval_expr(right, env)).await }; }
                if matches!(op, BinOp::Or) { let l = Box::pin(self.eval_expr(left, env)).await?; return if l.is_truthy() { Ok(l) } else { Box::pin(self.eval_expr(right, env)).await }; }
                let l = Box::pin(self.eval_expr(left, env)).await?;
                let r = Box::pin(self.eval_expr(right, env)).await?;
                Ok(match op {
                    BinOp::Add => eval_add(&l, &r),
                    BinOp::Sub => JsVal::Data(num_val(l.as_f64() - r.as_f64())),
                    BinOp::Mul => JsVal::Data(num_val(l.as_f64() * r.as_f64())),
                    BinOp::Div => JsVal::Data(num_val(l.as_f64() / r.as_f64())),
                    BinOp::Mod => JsVal::Data(num_val(l.as_f64() % r.as_f64())),
                    BinOp::Eq => JsVal::Data(Value::Bool(l.as_json() == r.as_json())),
                    BinOp::Neq => JsVal::Data(Value::Bool(l.as_json() != r.as_json())),
                    BinOp::Lt => JsVal::Data(Value::Bool(l.as_f64() < r.as_f64())),
                    BinOp::LtEq => JsVal::Data(Value::Bool(l.as_f64() <= r.as_f64())),
                    BinOp::Gt => JsVal::Data(Value::Bool(l.as_f64() > r.as_f64())),
                    BinOp::GtEq => JsVal::Data(Value::Bool(l.as_f64() >= r.as_f64())),
                    BinOp::And | BinOp::Or => JsVal::Data(Value::Null),
                })
            }
            Expr::Ternary { cond, then_expr, else_expr } => {
                if Box::pin(self.eval_expr(cond, env)).await?.is_truthy() { Box::pin(self.eval_expr(then_expr, env)).await }
                else { Box::pin(self.eval_expr(else_expr, env)).await }
            }
            Expr::Await(inner) => Box::pin(self.eval_expr(inner, env)).await,
            Expr::Arrow { params, body } => Ok(JsVal::Closure(Closure { params: params.clone(), body: body.clone(), env: env.clone() })),
            Expr::Call { callee, args } => self.eval_call(callee, args, env).await,
        }
    }

    async fn eval_call(&mut self, callee: &Expr, args: &[Expr], env: &HashMap<String, JsVal>) -> Result<JsVal, ExtError> {
        if let Expr::Member { target, prop } = callee {
            if matches!(target.as_ref(), Expr::Var(v) if v == "Promise") && prop == "all" {
                if let Some(Expr::Array(items)) = args.first() {
                    let mut tool_calls = Vec::new();
                    let mut all_tools = !items.is_empty();
                    for item in items {
                        if let Some((name, arg_expr)) = match_tool_call(item) {
                            let val = match arg_expr { Some(ae) => Box::pin(self.eval_expr(ae, env)).await?.as_json(), None => Value::Object(Map::new()) };
                            tool_calls.push((name, serde_json::to_string(&val)?));
                        } else { all_tools = false; break; }
                    }
                    if all_tools {
                        self.parallel_used = true;
                        let outcomes = join_all(tool_calls.into_iter().map(|(tool, args_json)| {
                            let invoker = Arc::clone(&self.invoker);
                            async move {
                                let t0 = Instant::now();
                                let res = invoker.call(&tool, &args_json).await;
                                let elapsed_ms = t0.elapsed().as_millis() as u64;
                                match res {
                                    Ok(output) => (ToolTrace { tool, success: true, output: output.clone(), elapsed_ms }, Value::String(output)),
                                    Err(err) => (ToolTrace { tool, success: false, output: err.clone(), elapsed_ms }, Value::String(format!("ERROR: {err}"))),
                                }
                            }
                        })).await;
                        let mut out_arr = Vec::with_capacity(outcomes.len());
                        for (trace, val) in outcomes { self.traces.push(trace); out_arr.push(val); }
                        return Ok(JsVal::Data(Value::Array(out_arr)));
                    }
                }
                return match args.first() { Some(e) => Box::pin(self.eval_expr(e, env)).await, None => Ok(JsVal::Data(Value::Array(vec![]))) };
            }
            if matches!(target.as_ref(), Expr::Var(v) if v == "tools") {
                let arg_val = match args.first() { Some(e) => Box::pin(self.eval_expr(e, env)).await?.as_json(), None => Value::Object(Map::new()) };
                let args_json = serde_json::to_string(&arg_val)?;
                let t0 = Instant::now();
                let res = self.invoker.call(prop, &args_json).await;
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                return match res {
                    Ok(output) => { self.traces.push(ToolTrace { tool: prop.clone(), success: true, output: output.clone(), elapsed_ms }); Ok(JsVal::Data(Value::String(output))) }
                    Err(err) => { self.traces.push(ToolTrace { tool: prop.clone(), success: false, output: err.clone(), elapsed_ms }); Err(ExtError::Codemode(format!("tool '{prop}' failed: {err}"))) }
                };
            }
            if let Expr::Var(ns) = target.as_ref() {
                match (ns.as_str(), prop.as_str()) {
                    ("JSON", "stringify") => {
                        let v = match args.first() { Some(e) => Box::pin(self.eval_expr(e, env)).await?.as_json(), None => Value::Null };
                        return Ok(JsVal::Data(Value::String(serde_json::to_string(&v)?)));
                    }
                    ("JSON", "parse") => {
                        let s = match args.first() { Some(e) => Box::pin(self.eval_expr(e, env)).await?.to_js_string(), None => "null".to_string() };
                        return Ok(JsVal::Data(serde_json::from_str(&s)?));
                    }
                    ("Object", "keys") => {
                        let v = match args.first() { Some(e) => Box::pin(self.eval_expr(e, env)).await?.as_json(), None => Value::Null };
                        let keys = match v { Value::Object(m) => m.into_iter().map(|(k, _)| Value::String(k)).collect(), _ => Vec::new() };
                        return Ok(JsVal::Data(Value::Array(keys)));
                    }
                    ("Array", "isArray") => {
                        let v = match args.first() { Some(e) => Box::pin(self.eval_expr(e, env)).await?.as_json(), None => Value::Null };
                        return Ok(JsVal::Data(Value::Bool(v.is_array())));
                    }
                    _ => {}
                }
            }
            let receiver = Box::pin(self.eval_expr(target, env)).await?;
            let mut eval_args = Vec::with_capacity(args.len());
            for a in args { eval_args.push(Box::pin(self.eval_expr(a, env)).await?); }
            return self.call_method(receiver, prop, eval_args).await;
        }
        let func = Box::pin(self.eval_expr(callee, env)).await?;
        let mut eval_args = Vec::with_capacity(args.len());
        for a in args { eval_args.push(Box::pin(self.eval_expr(a, env)).await?); }
        match func {
            JsVal::Closure(c) => self.call_closure(&c, &eval_args).await,
            other => Err(ExtError::Codemode(format!("value is not callable: {}", other.to_js_string()))),
        }
    }

    async fn call_closure(&mut self, c: &Closure, args: &[JsVal]) -> Result<JsVal, ExtError> {
        let mut local = c.env.clone();
        for (i, p) in c.params.iter().enumerate() {
            local.insert(p.clone(), args.get(i).cloned().unwrap_or(JsVal::Data(Value::Null)));
        }
        match &c.body {
            ArrowBody::Expr(e) => Box::pin(self.eval_expr(e, &local)).await,
            ArrowBody::Block(stmts) => { let (ret, last) = Box::pin(self.exec_block(stmts, &mut local)).await?; Ok(ret.unwrap_or(last)) }
        }
    }

    async fn call_method(&mut self, receiver: JsVal, method: &str, args: Vec<JsVal>) -> Result<JsVal, ExtError> {
        match receiver {
            JsVal::Data(Value::Array(arr)) => match method {
                "map" => {
                    let Some(JsVal::Closure(cb)) = args.first() else { return Err(ExtError::Codemode("array.map requires arrow callback".to_string())); };
                    let mut out = Vec::with_capacity(arr.len());
                    for (idx, item) in arr.into_iter().enumerate() {
                        out.push(self.call_closure(cb, &[JsVal::Data(item), JsVal::Data(Value::from(idx))]).await?.as_json());
                    }
                    Ok(JsVal::Data(Value::Array(out)))
                }
                "filter" => {
                    let Some(JsVal::Closure(cb)) = args.first() else { return Err(ExtError::Codemode("array.filter requires arrow callback".to_string())); };
                    let mut out = Vec::new();
                    for (idx, item) in arr.into_iter().enumerate() {
                        if self.call_closure(cb, &[JsVal::Data(item.clone()), JsVal::Data(Value::from(idx))]).await?.is_truthy() { out.push(item); }
                    }
                    Ok(JsVal::Data(Value::Array(out)))
                }
                "join" => {
                    let sep = args.first().map(JsVal::to_js_string).unwrap_or_else(|| ",".to_string());
                    Ok(JsVal::Data(Value::String(arr.into_iter().map(|v| JsVal::Data(v).to_js_string()).collect::<Vec<_>>().join(&sep))))
                }
                "includes" => Ok(JsVal::Data(Value::Bool(arr.contains(&args.first().map(JsVal::as_json).unwrap_or(Value::Null))))),
                "slice" => {
                    let start = args.first().map(|v| v.as_f64().max(0.0) as usize).unwrap_or(0);
                    let end = args.get(1).map(|v| v.as_f64().max(0.0) as usize).unwrap_or(arr.len());
                    Ok(JsVal::Data(Value::Array(arr.into_iter().skip(start).take(end.saturating_sub(start)).collect())))
                }
                other => Err(ExtError::Codemode(format!("unsupported array method '.{other}()'"))),
            },
            JsVal::Data(Value::String(s)) => match method {
                "trim" => Ok(JsVal::Data(Value::String(s.trim().to_string()))),
                "toUpperCase" => Ok(JsVal::Data(Value::String(s.to_uppercase()))),
                "toLowerCase" => Ok(JsVal::Data(Value::String(s.to_lowercase()))),
                "includes" => Ok(JsVal::Data(Value::Bool(s.contains(&args.first().map(JsVal::to_js_string).unwrap_or_default())))),
                "split" => {
                    let sep = args.first().map(JsVal::to_js_string).unwrap_or_default();
                    let parts = if sep.is_empty() { s.chars().map(|c| Value::String(c.to_string())).collect() } else { s.split(&sep).map(|p| Value::String(p.to_string())).collect() };
                    Ok(JsVal::Data(Value::Array(parts)))
                }
                "slice" => {
                    let chars: Vec<char> = s.chars().collect();
                    let start = args.first().map(|v| v.as_f64().max(0.0) as usize).unwrap_or(0);
                    let end = args.get(1).map(|v| v.as_f64().max(0.0) as usize).unwrap_or(chars.len());
                    Ok(JsVal::Data(Value::String(chars.into_iter().skip(start).take(end.saturating_sub(start)).collect())))
                }
                other => Err(ExtError::Codemode(format!("unsupported string method '.{other}()'"))),
            },
            other => Err(ExtError::Codemode(format!("cannot call method '.{method}()' on {}", other.to_js_string()))),
        }
    }
}

fn match_tool_call(expr: &Expr) -> Option<(String, Option<&Expr>)> {
    if let Expr::Call { callee, args } = expr {
        if let Expr::Member { target, prop } = callee.as_ref() {
            if matches!(target.as_ref(), Expr::Var(v) if v == "tools") { return Some((prop.clone(), args.first())); }
        }
    }
    None
}

fn eval_add(l: &JsVal, r: &JsVal) -> JsVal {
    if matches!(l, JsVal::Data(Value::String(_))) || matches!(r, JsVal::Data(Value::String(_))) {
        JsVal::Data(Value::String(format!("{}{}", l.to_js_string(), r.to_js_string())))
    } else {
        JsVal::Data(num_val(l.as_f64() + r.as_f64()))
    }
}

fn num_val(n: f64) -> Value {
    if n.is_finite() && n.fract() == 0.0 && n >= i64::MIN as f64 && n <= i64::MAX as f64 { Value::from(n as i64) }
    else { Number::from_f64(n).map(Value::Number).unwrap_or(Value::Null) }
}

/// Evaluates a sandboxed JavaScript snippet against `invoker`.
pub async fn evaluate_js(script: &str, invoker: Arc<dyn ToolInvoker>, step_limit: usize) -> Result<EvalOutcome, ExtError> {
    let tokens = tokenize(script)?;
    if tokens.is_empty() { return Err(ExtError::Codemode("codemode script is empty".to_string())); }
    let stmts = Parser::new(tokens).parse_program()?;
    let mut rt = Runtime { invoker, traces: Vec::new(), parallel_used: false, steps: 0, step_limit: step_limit.max(1) };
    let mut env = HashMap::new();
    let (ret, last) = rt.exec_block(&stmts, &mut env).await?;
    Ok(EvalOutcome { parallel: rt.parallel_used, traces: rt.traces, return_value: ret.unwrap_or(last).as_json(), steps: rt.steps })
}
