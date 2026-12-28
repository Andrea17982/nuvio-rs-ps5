//! Compact zero-dependency #![no_std] + alloc JSON parser and writer.
//! Supports objects, arrays, strings (full escapes + UTF-16 surrogate pairs),
//! numbers, booleans, null. Bounded recursion depth for untrusted addon payloads.

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

const MAX_DEPTH: usize = 48;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    /// Insertion-ordered pairs. `get` returns the last matching key.
    Object(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(pairs) => pairs.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Walk object keys; numeric segments also index into arrays.
    pub fn get_path(&self, path: &[&str]) -> Option<&Value> {
        let mut cur = self;
        for key in path {
            cur = match cur {
                Value::Array(items) => items.get(key.parse::<usize>().ok()?)?,
                _ => cur.get(key)?,
            };
        }
        Some(cur)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Value::Number(n) if n.is_finite() && *n >= 0.0 => Some(*n as u64),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Object(o) => Some(o.as_slice()),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidUtf8,
    UnexpectedByte(usize),
    UnexpectedEof,
    InvalidNumber,
    InvalidEscape,
    InvalidUnicode,
    DepthLimit,
    TrailingData,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidUtf8 => write!(f, "invalid utf-8"),
            Error::UnexpectedByte(pos) => write!(f, "unexpected byte at {}", pos),
            Error::UnexpectedEof => write!(f, "unexpected end of json"),
            Error::InvalidNumber => write!(f, "invalid number"),
            Error::InvalidEscape => write!(f, "invalid string escape"),
            Error::InvalidUnicode => write!(f, "invalid unicode escape"),
            Error::DepthLimit => write!(f, "nesting depth limit exceeded"),
            Error::TrailingData => write!(f, "trailing data after json"),
        }
    }
}

pub fn parse(input: &str) -> Result<Value, Error> {
    let mut p = Parser { b: input.as_bytes(), pos: 0, depth: 0 };
    p.skip_ws();
    let v = p.value()?;
    p.skip_ws();
    if p.pos != p.b.len() {
        return Err(Error::TrailingData);
    }
    Ok(v)
}

pub fn parse_bytes(input: &[u8]) -> Result<Value, Error> {
    let s = core::str::from_utf8(input).map_err(|_| Error::InvalidUtf8)?;
    parse(s)
}

struct Parser<'a> {
    b: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.b.len() && matches!(self.b[self.pos], b' ' | b'\t' | b'\r' | b'\n') {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.pos).copied()
    }

    fn value(&mut self) -> Result<Value, Error> {
        self.skip_ws();
        let c = self.peek().ok_or(Error::UnexpectedEof)?;
        match c {
            b'n' => self.literal(b"null", Value::Null),
            b't' => self.literal(b"true", Value::Bool(true)),
            b'f' => self.literal(b"false", Value::Bool(false)),
            b'"' => self.string().map(Value::String),
            b'[' => self.array(),
            b'{' => self.object(),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(Error::UnexpectedByte(self.pos)),
        }
    }

    fn literal(&mut self, lit: &[u8], val: Value) -> Result<Value, Error> {
        if self.b[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(Error::UnexpectedByte(self.pos))
        }
    }

    fn hex4(&mut self) -> Result<u16, Error> {
        if self.pos + 4 > self.b.len() {
            return Err(Error::UnexpectedEof);
        }
        let mut v: u16 = 0;
        for i in 0..4 {
            let c = self.b[self.pos + i];
            let d = match c {
                b'0'..=b'9' => (c - b'0') as u16,
                b'a'..=b'f' => (c - b'a' + 10) as u16,
                b'A'..=b'F' => (c - b'A' + 10) as u16,
                _ => return Err(Error::InvalidUnicode),
            };
            v = (v << 4) | d;
        }
        self.pos += 4;
        Ok(v)
    }

    fn push_char(out: &mut String, cp: u32) -> Result<(), Error> {
        let ch = char::from_u32(cp).ok_or(Error::InvalidUnicode)?;
        let mut buf = [0u8; 4];
        out.push_str(ch.encode_utf8(&mut buf));
        Ok(())
    }

    fn string(&mut self) -> Result<String, Error> {
        if self.peek() != Some(b'"') {
            return Err(Error::UnexpectedByte(self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        loop {
            let c = self.peek().ok_or(Error::UnexpectedEof)?;
            match c {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let e = self.peek().ok_or(Error::UnexpectedEof)?;
                    self.pos += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hi = self.hex4()?;
                            // Half a pair, from a text cut inside an emoji, becomes U+FFFD.
                            let cp = if (0xD800..=0xDBFF).contains(&hi) {
                                let after = self.pos;
                                let mut lo = 0;
                                if self.b[after..].starts_with(b"\\u") {
                                    self.pos += 2;
                                    lo = self.hex4()?;
                                }
                                if (0xDC00..=0xDFFF).contains(&lo) {
                                    0x10000 + (((hi as u32 - 0xD800) << 10) | (lo as u32 - 0xDC00))
                                } else {
                                    self.pos = after;
                                    0xFFFD
                                }
                            } else if (0xDC00..=0xDFFF).contains(&hi) {
                                0xFFFD
                            } else {
                                hi as u32
                            };
                            Self::push_char(&mut out, cp)?;
                        }
                        _ => return Err(Error::InvalidEscape),
                    }
                }
                0x00..=0x1F => return Err(Error::UnexpectedByte(self.pos)),
                _ => {
                    // Copy a UTF-8 sequence verbatim; overall input was validated as UTF-8.
                    let start = self.pos;
                    let len = utf8_seq_len(c).ok_or(Error::InvalidUtf8)?;
                    if start + len > self.b.len() {
                        return Err(Error::InvalidUtf8);
                    }
                    out.push_str(core::str::from_utf8(&self.b[start..start + len]).map_err(|_| Error::InvalidUtf8)?);
                    self.pos += len;
                }
            }
        }
    }

    fn number(&mut self) -> Result<Value, Error> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(Error::InvalidNumber),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(Error::InvalidNumber);
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(Error::InvalidNumber);
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let s = core::str::from_utf8(&self.b[start..self.pos]).map_err(|_| Error::InvalidNumber)?;
        let n: f64 = s.parse().map_err(|_| Error::InvalidNumber)?;
        if !n.is_finite() {
            return Err(Error::InvalidNumber);
        }
        Ok(Value::Number(n))
    }

    fn enter(&mut self) -> Result<(), Error> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Error::DepthLimit);
        }
        Ok(())
    }

    fn array(&mut self) -> Result<Value, Error> {
        self.enter()?;
        self.pos += 1; // '['
        let mut out = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Value::Array(out));
        }
        loop {
            out.push(self.value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(Value::Array(out));
                }
                Some(_) => return Err(Error::UnexpectedByte(self.pos)),
                None => return Err(Error::UnexpectedEof),
            }
        }
    }

    fn object(&mut self) -> Result<Value, Error> {
        self.enter()?;
        self.pos += 1; // '{'
        let mut out = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Value::Object(out));
        }
        loop {
            self.skip_ws();
            let key = self.string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(Error::UnexpectedByte(self.pos));
            }
            self.pos += 1;
            let val = self.value()?;
            out.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(Value::Object(out));
                }
                Some(_) => return Err(Error::UnexpectedByte(self.pos)),
                None => return Err(Error::UnexpectedEof),
            }
        }
    }
}

fn utf8_seq_len(first: u8) -> Option<usize> {
    if first < 0x80 {
        Some(1)
    } else if first >= 0xC2 && first <= 0xDF {
        Some(2)
    } else if first >= 0xE0 && first <= 0xEF {
        Some(3)
    } else if first >= 0xF0 && first <= 0xF4 {
        Some(4)
    } else {
        None
    }
}

pub fn write_to(v: &Value, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => {
            if !n.is_finite() {
                out.push_str("null");
            } else {
                let abs_n = if *n < 0.0 { -*n } else { *n };
                if abs_n < 1e15 && (*n as i64) as f64 == *n {
                    out.push_str(&format!("{}", *n as i64));
                } else {
                    out.push_str(&format!("{}", n));
                }
            }
        }
        Value::String(s) => write_string(s, out),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_to(item, out);
            }
            out.push(']');
        }
        Value::Object(pairs) => {
            out.push('{');
            for (i, (k, val)) in pairs.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(k, out);
                out.push(':');
                write_to(val, out);
            }
            out.push('}');
        }
    }
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn to_string(v: &Value) -> String {
    let mut out = String::new();
    write_to(v, &mut out);
    out
}

pub fn s(t: &str) -> Value {
    Value::String(String::from(t))
}

pub fn num(n: f64) -> Value {
    Value::Number(n)
}

pub fn boolean(b: bool) -> Value {
    Value::Bool(b)
}

pub fn object(pairs: &[(&str, Value)]) -> Value {
    Value::Object(pairs.iter().map(|(k, v)| (String::from(*k), v.clone())).collect())
}

pub fn array(items: Vec<Value>) -> Value {
    Value::Array(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn roundtrip_nested() {
        let src = r#"{"id":"org.example","n":-12.5e2,"ok":true,"nil":null,"a":[1,{"k":"v\n\"\\"}]}"#;
        let v = parse(src).unwrap();
        assert_eq!(v.get("id").and_then(Value::as_str), Some("org.example"));
        assert_eq!(v.get("n").and_then(Value::as_f64), Some(-1250.0));
        assert_eq!(v.get("ok").and_then(Value::as_bool), Some(true));
        assert!(v.get("nil").unwrap().is_null());
        assert_eq!(v.get_path(&["a", "1", "k"]).and_then(Value::as_str), Some("v\n\"\\"));
        let encoded = to_string(&v);
        assert_eq!(parse(&encoded).unwrap(), v);
    }

    #[test]
    fn unicode_escapes() {
        let v = parse(r#""A\u0041\u00e9\uD83D\uDE00\/""#).unwrap();
        assert_eq!(v.as_str(), Some("AAé😀/"));
        assert_eq!(to_string(&v), "\"AAé😀/\"");
        for (src, want) in [
            (r#""a\uD800""#, "a\u{FFFD}"),
            (r#""\uDC00b""#, "\u{FFFD}b"),
            (r#""\uD83C\u0041""#, "\u{FFFD}A"),
            (r#""\uD83C\uD83D\uDE00""#, "\u{FFFD}\u{1F600}"),
            (r#""\uD83C\n""#, "\u{FFFD}\n"),
        ] {
            assert_eq!(parse(src).unwrap().as_str(), Some(want));
        }
        assert!(parse(r#""\uD83C\uZZZZ""#).is_err());
        assert!(parse(r#""\uD83C"#).is_err());
    }

    #[test]
    fn rejects_bad_inputs() {
        assert!(parse("").is_err());
        assert!(parse("{").is_err());
        assert!(parse("[1,]").is_err());
        assert!(parse(r#"{"a":1}"#).is_ok());
        assert!(parse(r#"{"a":1} extra"#).is_err());
        assert!(parse("01").is_err());
        assert!(parse("1e").is_err());
        assert!(parse(r#""a\q""#).is_err());
        assert!(parse_bytes(&[0xFF, 0xFE]).is_err());
    }

    #[test]
    fn depth_limit() {
        let mut deep = String::from("[");
        for _ in 0..100 {
            deep.push('[');
        }
        for _ in 0..100 {
            deep.push(']');
        }
        deep.push(']');
        assert_eq!(parse(&deep), Err(Error::DepthLimit));
    }

    #[test]
    fn writer_builders() {
        let v = object(&[("a", num(3.0)), ("b", array(vec![boolean(false), s("x")]))]);
        assert_eq!(to_string(&v), "{\"a\":3,\"b\":[false,\"x\"]}");
        assert_eq!(v.get("a").and_then(Value::as_u64), Some(3));
    }
}
