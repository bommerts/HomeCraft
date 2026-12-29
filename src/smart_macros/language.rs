//! The small expression language behind live macros: a bounded reader and a
//! printer. It has no loops, no assignments, no files and no script engine.
//! The Chief translator reads its data-only subset with the same reader.
use crate::*;
use std::borrow::Cow;

/// Longest expression that can be saved, in bytes.
pub(super) const MAX_SOURCE: usize = 8192;
/// Deepest nesting of parentheses, calls and text insertions.
pub(super) const MAX_DEPTH: usize = 32;
/// Most values joined one after another without brackets.
const MAX_CHAIN: usize = 48;
/// Most parts in one expression.
const MAX_NODES: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Op {
    Or,
    And,
    Same,
    Differs,
    Less,
    AtMost,
    More,
    AtLeast,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

impl Op {
    fn read(symbol: &str) -> Option<Self> {
        Some(match symbol {
            "||" | "or" => Self::Or,
            "&&" | "and" => Self::And,
            "==" => Self::Same,
            "!=" => Self::Differs,
            "<" => Self::Less,
            "<=" => Self::AtMost,
            ">" => Self::More,
            ">=" => Self::AtLeast,
            "+" => Self::Add,
            "-" => Self::Subtract,
            "*" => Self::Multiply,
            "/" => Self::Divide,
            "%" => Self::Remainder,
            _ => return None,
        })
    }

    fn symbol(self) -> &'static str {
        match self {
            Self::Or => "or",
            Self::And => "and",
            Self::Same => "==",
            Self::Differs => "!=",
            Self::Less => "<",
            Self::AtMost => "<=",
            Self::More => ">",
            Self::AtLeast => ">=",
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Remainder => "%",
        }
    }

    fn rank(self) -> u8 {
        match self {
            Self::Or => 1,
            Self::And => 2,
            Self::Same
            | Self::Differs
            | Self::Less
            | Self::AtMost
            | Self::More
            | Self::AtLeast => 4,
            Self::Add | Self::Subtract => 5,
            Self::Multiply | Self::Divide | Self::Remainder => 6,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Expr {
    Nothing,
    Flag(bool),
    Number(f64),
    Text(String),
    /// Text with inserted values.
    Join(Vec<Expr>),
    /// Another macro, written `%name%`.
    Macro(String),
    /// A property of the attached object, or one of the starting names.
    Name(String),
    /// `value.name` or `value.name(arguments)`.
    Member(Box<Expr>, String, Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    List(Vec<Expr>),
    Not(Box<Expr>),
    Minus(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
    Choose(Box<Expr>, Box<Expr>, Box<Expr>),
}

impl Expr {
    pub(super) fn call(name: &str, args: Vec<Expr>) -> Self {
        Self::Call(name.to_owned(), args)
    }
    pub(super) fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }
    pub(super) fn member(self, name: &str, args: Vec<Expr>) -> Self {
        Self::Member(Box::new(self), name.to_owned(), args)
    }
    pub(super) fn binary(op: Op, a: Self, b: Self) -> Self {
        Self::Binary(op, Box::new(a), Box::new(b))
    }
    pub(super) fn choose(test: Self, yes: Self, no: Self) -> Self {
        Self::Choose(Box::new(test), Box::new(yes), Box::new(no))
    }

    /// Join neighboring literal text and unwrap a single piece.
    pub(super) fn joined(parts: Vec<Expr>) -> Self {
        let mut out: Vec<Expr> = Vec::new();
        let mut add = |part: Expr| match (out.last_mut(), part) {
            (_, Self::Text(text)) if text.is_empty() => {}
            (Some(Self::Text(last)), Self::Text(text)) => last.push_str(&text),
            (_, part) => out.push(part),
        };
        for part in parts {
            match part {
                Self::Join(inner) => inner.into_iter().for_each(&mut add),
                part => add(part),
            }
        }
        match out.len() {
            0 => Self::Text(String::new()),
            1 if matches!(out[0], Self::Text(_)) => out.remove(0),
            _ => Self::Join(out),
        }
    }

    pub(super) fn children(&self) -> Vec<&Expr> {
        match self {
            Self::Join(list) | Self::Call(_, list) | Self::List(list) => list.iter().collect(),
            Self::Member(base, _, list) => std::iter::once(&**base).chain(list).collect(),
            Self::Not(a) | Self::Minus(a) => vec![a],
            Self::Index(a, b) | Self::Binary(_, a, b) => vec![a, b],
            Self::Choose(a, b, c) => vec![a, b, c],
            _ => Vec::new(),
        }
    }

    /// Whether any part of the expression passes the test.
    pub(super) fn any(&self, test: &dyn Fn(&Expr) -> bool) -> bool {
        test(self) || self.children().into_iter().any(|part| part.any(test))
    }

    /// The expression as it is stored and shown for editing.
    pub(super) fn source(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, 0);
        out
    }

    fn write_list(list: &[Expr], out: &mut String) {
        for (i, item) in list.iter().enumerate() {
            if i != 0 {
                out.push_str(", ");
            }
            item.write(out, 0);
        }
    }

    fn write(&self, out: &mut String, rank: u8) {
        let own = match self {
            Self::Choose(..) => 0,
            Self::Binary(op, ..) => op.rank(),
            Self::Not(_) => 3,
            Self::Minus(_) => 7,
            Self::Number(n) if *n < 0. => 7,
            _ => 9,
        };
        let wrap = own < rank;
        if wrap {
            out.push('(');
        }
        match self {
            Self::Nothing => out.push_str("nil"),
            Self::Flag(on) => out.push_str(if *on { "true" } else { "false" }),
            Self::Number(n) => out.push_str(&format!("{n}")),
            Self::Text(text) => {
                out.push('"');
                write_text(text, out);
                out.push('"');
            }
            Self::Join(parts) => {
                out.push('"');
                for part in parts {
                    match part {
                        Self::Text(text) => write_text(text, out),
                        part => {
                            out.push_str("#{");
                            part.write(out, 0);
                            out.push('}');
                        }
                    }
                }
                out.push('"');
            }
            Self::Macro(name) => {
                out.push('%');
                out.push_str(name);
                out.push('%');
            }
            Self::Name(name) => out.push_str(name),
            Self::Member(base, name, args) => {
                base.write(out, 8);
                out.push('.');
                out.push_str(name);
                if !args.is_empty() {
                    out.push('(');
                    Self::write_list(args, out);
                    out.push(')');
                }
            }
            Self::Index(base, index) => {
                base.write(out, 8);
                out.push('[');
                index.write(out, 0);
                out.push(']');
            }
            Self::Call(name, args) => {
                out.push_str(name);
                out.push('(');
                Self::write_list(args, out);
                out.push(')');
            }
            Self::List(list) => {
                out.push('[');
                Self::write_list(list, out);
                out.push(']');
            }
            Self::Not(a) => {
                out.push_str("not ");
                a.write(out, 4);
            }
            Self::Minus(a) => {
                out.push('-');
                a.write(out, 8);
            }
            Self::Binary(op, a, b) => {
                // Comparisons do not chain, so both sides need a higher rank.
                let left = own + u8::from(own == 4);
                a.write(out, left);
                out.push(' ');
                out.push_str(op.symbol());
                out.push(' ');
                b.write(out, own + 1);
            }
            Self::Choose(test, yes, no) => {
                test.write(out, 1);
                out.push_str(" ? ");
                yes.write(out, 1);
                out.push_str(" : ");
                no.write(out, 0);
            }
        }
        if wrap {
            out.push(')');
        }
    }
}

fn write_text(text: &str, out: &mut String) {
    let bytes = text.as_bytes();
    for (i, c) in text.char_indices() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => {}
            '#' if bytes.get(i + 1) == Some(&b'{') => out.push_str("\\#"),
            '%' if macro_token(&bytes[i..]).is_some() => out.push_str("\\%"),
            c => out.push(c),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Piece {
    Text(String),
    Macro(String),
    Code(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Token {
    Number(f64),
    Text(Vec<Piece>),
    /// Only the Chief reader accepts a pattern, and only as a literal.
    Pattern(String),
    Word(String),
    Macro(String),
    Symbol(&'static str),
    Line,
    End,
}

/// Longest symbols first.
const SYMBOLS: [&str; 34] = [
    "&&", "||", "==", "!=", "<=", ">=", "&.", "=>", "+=", "<<", "<", ">", "+", "-", "*", "/", "%", "!", "?",
    ":", ".", ",", "(", ")", "[", "]", "{", "}", "=", "|", "&", ";", "$", "@",
];

/// Ruby method names that end in a question mark.
const QUESTIONS: [&str; 9] = [
    "nil",
    "empty",
    "include",
    "respond_to",
    "start_with",
    "end_with",
    "zero",
    "defined",
    "key",
];

fn word_char(c: u8, first: bool) -> bool {
    c == b'_' || c.is_ascii_alphabetic() || (!first && c.is_ascii_digit())
}

/// Take one quoted text whose first quote is at `at`, and return what follows.
fn quoted(source: &str, at: usize) -> Result<(Vec<Piece>, usize), String> {
    let bytes = source.as_bytes();
    let quote = bytes[at];
    let mut pieces = Vec::new();
    let mut text = String::new();
    let mut i = at + 1;
    let flush = |text: &mut String, pieces: &mut Vec<Piece>| {
        if !text.is_empty() {
            pieces.push(Piece::Text(std::mem::take(text)));
        }
    };
    loop {
        let Some(c) = source.get(i..).and_then(|rest| rest.chars().next()) else {
            return Err("A closing quote is missing.".into());
        };
        let next = bytes.get(i + 1).copied();
        i += c.len_utf8();
        match c {
            c if c as u32 == u32::from(quote) => break,
            '\\' if quote == b'\'' => match next {
                Some(b'\'' | b'\\') => {
                    text.push(char::from(next.unwrap_or(b'\\')));
                    i += 1;
                }
                _ => text.push('\\'),
            },
            '\\' => {
                let Some(e) = source[i..].chars().next() else {
                    return Err("A closing quote is missing.".into());
                };
                i += e.len_utf8();
                text.push(match e {
                    'n' => '\n',
                    't' => '\t',
                    'r' | '0'..='9' | 'x' | 'u' => {
                        return Err(format!("The text code \\{e} is not supported."))
                    }
                    e => e,
                });
            }
            '#' if quote == b'"' && next == Some(b'{') => {
                let end = code_end(source, i + 1)?;
                flush(&mut text, &mut pieces);
                pieces.push(Piece::Code(source[i + 1..end].to_owned()));
                i = end + 1;
            }
            '%' => match macro_token(&bytes[i - 1..]) {
                Some(n) => {
                    flush(&mut text, &mut pieces);
                    pieces.push(Piece::Macro(source[i..i + n].to_owned()));
                    i += n + 1;
                }
                None => text.push('%'),
            },
            '\0' => return Err("The expression contains an invalid character.".into()),
            c => text.push(c),
        }
    }
    flush(&mut text, &mut pieces);
    Ok((pieces, i))
}

/// Position of the brace that closes inserted code starting at `from`.
fn code_end(source: &str, from: usize) -> Result<usize, String> {
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    let mut quote = None;
    let mut i = from;
    while let Some(&c) = bytes.get(i) {
        match quote {
            Some(_) if c == b'\\' => i += 1,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                b'"' | b'\'' => quote = Some(c),
                b'{' => depth += 1,
                b'}' if depth == 0 => return Ok(i),
                b'}' => depth -= 1,
                _ => {}
            },
        }
        i += 1;
    }
    Err("An inserted value is missing its closing }.".into())
}

/// Split the source into words, numbers, texts and symbols. Line ends matter
/// only to the Chief reader.
fn tokens(source: &str, chief: bool) -> Result<Vec<Token>, String> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(&c) = bytes.get(i) {
        let before_value = matches!(
            out.last(),
            Some(Token::Symbol("(" | "," | "[" | "=" | "=="))
        );
        if c == b'\n' {
            if chief {
                out.push(Token::Line);
            }
            i += 1;
        } else if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'#' {
            while bytes.get(i).is_some_and(|&c| c != b'\n') {
                i += 1;
            }
        } else if c.is_ascii_digit() {
            let start = i;
            let digits = |mut i: usize| {
                while bytes.get(i).is_some_and(|c| c.is_ascii_digit()) {
                    i += 1;
                }
                i
            };
            i = digits(i);
            if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
                i = digits(i + 1);
            }
            let number: f64 = source[start..i].parse().map_err(|_| "Invalid number.")?;
            if number > 1e15 {
                return Err("A number is too large.".into());
            }
            out.push(Token::Number(number));
        } else if c == b'"' || c == b'\'' {
            let (pieces, next) = quoted(source, i)?;
            out.push(Token::Text(pieces));
            i = next;
        } else if word_char(c, true) {
            let start = i;
            while bytes.get(i).is_some_and(|&c| word_char(c, false)) {
                i += 1;
            }
            let mut word = source[start..i].to_owned();
            if bytes.get(i) == Some(&b'?') && QUESTIONS.contains(&word.as_str()) {
                word.push('?');
                i += 1;
            }
            out.push(Token::Word(word));
        } else if let Some(n) = macro_token(&bytes[i..]) {
            out.push(Token::Macro(source[i + 1..=i + n].to_owned()));
            i += n + 2;
        } else if chief && c == b'/' && before_value {
            let end = source[i + 1..]
                .find('/')
                .ok_or("Text patterns are not supported.")?;
            let mut pattern = source[i + 1..i + 1 + end].to_owned();
            i += end + 2;
            // Options such as i follow the pattern.
            let start = i;
            while bytes.get(i).is_some_and(u8::is_ascii_lowercase) {
                i += 1;
            }
            if i > start {
                pattern.insert_str(0, &format!("(?{})", &source[start..i]));
            }
            out.push(Token::Pattern(pattern));
        } else if chief
            && c == b':'
            && before_value
            && bytes.get(i + 1).is_some_and(|&c| word_char(c, true))
        {
            let start = i + 1;
            i = start;
            while bytes.get(i).is_some_and(|&c| word_char(c, false)) {
                i += 1;
            }
            out.push(Token::Text(vec![Piece::Text(source[start..i].to_owned())]));
        } else {
            let symbol = SYMBOLS
                .into_iter()
                .find(|s| source[i..].starts_with(s))
                .ok_or_else(|| {
                    let c = source[i..].chars().next().unwrap_or(' ');
                    format!("\"{c}\" is not understood here.")
                })?;
            out.push(Token::Symbol(symbol));
            i += symbol.len();
        }
        if out.len() > 2 * MAX_NODES {
            return Err("The expression is too long.".into());
        }
    }
    out.push(Token::End);
    Ok(out)
}

pub(super) struct Reader {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
    nodes: usize,
    chief: bool,
    /// Open brackets. Line ends inside them mean nothing.
    open: usize,
}

impl Reader {
    pub(super) fn new(source: &str, chief: bool) -> Result<Self, String> {
        let limit = if chief { 4 * MAX_SOURCE } else { MAX_SOURCE };
        if source.len() > limit {
            return Err("The expression is too long.".into());
        }
        Ok(Self {
            tokens: tokens(source, chief)?,
            at: 0,
            depth: 0,
            nodes: 0,
            chief,
            open: 0,
        })
    }

    pub(super) fn peek(&self) -> &Token {
        &self.tokens[self.at.min(self.tokens.len() - 1)]
    }
    pub(super) fn peek_after(&self) -> &Token {
        &self.tokens[(self.at + 1).min(self.tokens.len() - 1)]
    }
    pub(super) fn next(&mut self) -> Token {
        let token = self.peek().clone();
        self.at = (self.at + 1).min(self.tokens.len() - 1);
        token
    }
    pub(super) fn skip_lines(&mut self) {
        while matches!(self.peek(), Token::Line | Token::Symbol(";")) {
            self.at += 1;
        }
    }
    pub(super) fn symbol(&mut self, symbol: &str) -> bool {
        if self.open > 0 && symbol != "." {
            while *self.peek() == Token::Line {
                self.at += 1;
            }
        }
        let found = matches!(self.peek(), Token::Symbol(s) if *s == symbol);
        if found {
            self.at += 1;
        }
        found
    }
    pub(super) fn word(&mut self, word: &str) -> bool {
        let found = matches!(self.peek(), Token::Word(w) if w == word);
        if found {
            self.at += 1;
        }
        found
    }
    pub(super) fn expect(&mut self, symbol: &str) -> Result<(), String> {
        if self.symbol(symbol) {
            Ok(())
        } else {
            Err(format!("\"{symbol}\" is missing."))
        }
    }
    pub(super) fn ended(&self) -> bool {
        *self.peek() == Token::End
    }

    fn count(&mut self) -> Result<(), String> {
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return Err("The expression has too many parts.".into());
        }
        Ok(())
    }

    /// Run one nested part, refusing hostile nesting before the stack grows.
    pub(super) fn nested<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        self.enter()?;
        let result = read(self);
        self.leave();
        result
    }

    /// Count one level of a script block. Pair with leave.
    pub(super) fn enter(&mut self) -> Result<(), String> {
        if self.depth >= MAX_DEPTH {
            return Err("The expression is nested too deeply.".into());
        }
        self.depth += 1;
        Ok(())
    }
    pub(super) fn leave(&mut self) {
        self.depth -= 1;
    }
    pub(super) fn mark(&self) -> usize {
        self.at
    }
    pub(super) fn rewind(&mut self, mark: usize) {
        self.at = mark;
    }

    pub(super) fn expression(&mut self) -> Result<Expr, String> {
        self.nested(|r| {
            let test = r.operation(1)?;
            if !r.symbol("?") {
                return Ok(test);
            }
            r.continue_line();
            let yes = r.expression()?;
            r.continue_line();
            r.expect(":")?;
            r.continue_line();
            let no = r.expression()?;
            r.count()?;
            Ok(Expr::choose(test, yes, no))
        })
    }

    fn continue_line(&mut self) {
        while *self.peek() == Token::Line {
            self.at += 1;
        }
    }

    fn operator(&self) -> Option<Op> {
        match self.peek() {
            Token::Symbol(s) => Op::read(s),
            Token::Word(w) if w == "and" || w == "or" => Op::read(w),
            _ => None,
        }
    }

    fn operation(&mut self, rank: u8) -> Result<Expr, String> {
        let mut left = if self.symbol("!") {
            // Ruby binds ! to the next value alone.
            let value = self.nested(Self::value)?;
            Expr::Not(Box::new(value))
        } else if self.word("not") {
            Expr::Not(Box::new(self.nested(|r| r.operation(4))?))
        } else {
            self.value()?
        };
        // Every joined value makes the finished tree one level deeper.
        let mut joined = 0;
        loop {
            if self.open > 0 {
                self.continue_line();
            }
            let Some(op) = self.operator().filter(|op| op.rank() >= rank) else {
                return Ok(left);
            };
            self.next();
            self.continue_line();
            self.count()?;
            let right = self.nested(|r| r.operation(op.rank() + 1))?;
            left = Expr::binary(op, left, right);
            joined += 1;
            if joined > MAX_CHAIN {
                return Err("Too many values are joined. Place them in one text.".into());
            }
            if op.rank() == 4 && self.operator().is_some_and(|op| op.rank() == 4) {
                return Err("Join two comparisons with \"and\".".into());
            }
        }
    }

    fn value(&mut self) -> Result<Expr, String> {
        if self.symbol("-") {
            let value = self.nested(Self::value)?;
            return Ok(match value {
                Expr::Number(n) => Expr::Number(-n),
                value => Expr::Minus(Box::new(value)),
            });
        }
        let mut value = self.primary()?;
        // Each step wraps the value once more, so a long chain is as deep as
        // nested brackets when it is worked out.
        let mut links = 0;
        loop {
            let before = self.at;
            if self.chief {
                self.continue_line();
            }
            if self.symbol(".") || self.symbol("&.") {
                let Token::Word(name) = self.next() else {
                    return Err("A property name is missing after the period.".into());
                };
                let mut args = self.arguments()?.unwrap_or_default();
                if self.chief {
                    args.extend(self.script_block()?);
                }
                value = value.member(&name, args);
            } else {
                self.at = before;
                if self.open > 0 {
                    self.continue_line();
                }
                if !self.symbol("[") {
                    return Ok(value);
                }
                self.open += 1;
                let index = self.expression()?;
                self.expect("]")?;
                self.open -= 1;
                value = Expr::Index(Box::new(value), Box::new(index));
            }
            self.count()?;
            links += 1;
            if links > MAX_DEPTH {
                return Err("The expression is nested too deeply.".into());
            }
        }
    }

    /// `{ |item| value }` or `do |item| value end` after a Chief method.
    fn script_block(&mut self) -> Result<Option<Expr>, String> {
        let braces = matches!(self.peek(), Token::Symbol("{"));
        if !braces && !matches!(self.peek(), Token::Word(w) if w == "do") {
            return Ok(None);
        }
        self.next();
        self.expect("|")?;
        let Token::Word(item) = self.next() else {
            return Err("A script block could not be read.".into());
        };
        self.expect("|")?;
        self.skip_lines();
        let open = std::mem::take(&mut self.open);
        let body = self.expression()?;
        self.open = open;
        self.skip_lines();
        if !(if braces {
            self.symbol("}")
        } else {
            self.word("end")
        }) {
            return Err("A script block has more than one step.".into());
        }
        Ok(Some(Expr::call("block", vec![Expr::Text(item), body])))
    }

    /// Arguments in brackets, if there are any.
    fn arguments(&mut self) -> Result<Option<Vec<Expr>>, String> {
        if !matches!(self.peek(), Token::Symbol("(")) {
            return Ok(None);
        }
        self.next();
        self.list(")").map(Some)
    }

    fn list(&mut self, end: &str) -> Result<Vec<Expr>, String> {
        self.open += 1;
        let mut list = Vec::new();
        while !self.symbol(end) {
            if !list.is_empty() {
                self.expect(",")?;
                if self.symbol(end) {
                    break;
                }
            }
            self.continue_line();
            list.push(self.expression()?);
        }
        self.open -= 1;
        Ok(list)
    }

    pub(super) fn pieces(&mut self, pieces: Vec<Piece>) -> Result<Expr, String> {
        let mut parts = Vec::with_capacity(pieces.len());
        for piece in pieces {
            self.count()?;
            parts.push(match piece {
                Piece::Text(text) => Expr::Text(text),
                Piece::Macro(name) => Expr::Macro(name),
                Piece::Code(code) => self.nested(|r| r.inserted(&code))?,
            });
        }
        Ok(Expr::joined(parts))
    }

    fn inserted(&mut self, code: &str) -> Result<Expr, String> {
        let mut inner = Self {
            tokens: tokens(code, self.chief)?,
            at: 0,
            depth: self.depth,
            nodes: self.nodes,
            chief: self.chief,
            open: 1,
        };
        let value = inner.expression()?;
        inner.continue_line();
        if !inner.ended() {
            return Err("An inserted value is not a single expression.".into());
        }
        self.nodes = inner.nodes;
        Ok(value)
    }

    fn primary(&mut self) -> Result<Expr, String> {
        self.count()?;
        if self.open > 0 {
            self.continue_line();
        }
        match self.next() {
            Token::Number(n) => Ok(Expr::Number(n)),
            Token::Text(pieces) => self.pieces(pieces),
            Token::Pattern(text) if self.chief => Ok(Expr::call("pattern", vec![Expr::Text(text)])),
            Token::Macro(name) => Ok(Expr::Macro(name)),
            Token::Symbol("(") => {
                self.open += 1;
                let value = self.expression()?;
                self.expect(")")?;
                self.open -= 1;
                Ok(value)
            }
            Token::Symbol("[") => Ok(Expr::List(self.list("]")?)),
            // `map(&:strip)` calls one method on every item.
            Token::Symbol("&") if self.chief && self.symbol(":") => {
                let Token::Word(name) = self.next() else {
                    return Err("A script block could not be read.".into());
                };
                let body = Expr::Name("it".into()).member(&name, Vec::new());
                Ok(Expr::call("block", vec![Expr::text("it"), body]))
            }
            Token::Word(word) => match word.as_str() {
                "true" => Ok(Expr::Flag(true)),
                "false" => Ok(Expr::Flag(false)),
                "nil" => Ok(Expr::Nothing),
                "if" | "begin" | "case" | "unless" | "while" | "for" | "def" | "do" | "end"
                | "then" | "else" | "elsif" | "rescue" | "lambda" | "proc" | "return"
                    if self.chief =>
                {
                    Err(format!("it uses the script word {word}"))
                }
                _ => Ok(match self.arguments()? {
                    Some(args) => Expr::Call(word, args),
                    None => Expr::Name(word),
                }),
            },
            Token::End | Token::Line => Err("The expression is not complete.".into()),
            Token::Pattern(_) => Err("Text patterns are not supported.".into()),
            Token::Symbol(s) => Err(format!("\"{s}\" is not understood here.")),
        }
    }
}

/// Read a whole live expression.
pub(super) fn read(source: &str) -> Result<Expr, String> {
    let mut reader = Reader::new(source, false)?;
    let value = reader.expression()?;
    match reader.next() {
        Token::End => Ok(value),
        Token::Symbol("=") => Err("Use == to compare two values.".into()),
        _ => Err("Join separate values with + or place them in one text.".into()),
    }
}

/// Plain digits, with at most four decimals.
pub(super) fn plain_number(n: f64) -> Cow<'static, str> {
    if !n.is_finite() {
        return "?".into();
    }
    if n.abs() >= 1e15 {
        return significant_text(n, 12).into();
    }
    decimals(n, 4).into()
}

pub(super) fn decimals(n: f64, places: usize) -> String {
    // Rounding the scaled value first sends exact halves away from zero.
    let scale = 10f64.powi(places as i32);
    let rounded = (n * scale).round() / scale;
    let text = format!("{rounded:.places$}");
    let text = if places > 0 {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" { "0" } else { text }.to_owned()
}
