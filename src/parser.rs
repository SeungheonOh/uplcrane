use num_bigint::BigInt;
use std::fmt;
use std::str::FromStr;

use crate::ast::{
    BlsG1, BlsG2, Builtin, Constant, Name, PlutusData, PlutusValue, Program, Term, Type, Version,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub pos: usize,
}

impl ParseError {
    pub fn new(message: impl Into<String>, pos: usize) -> Self {
        Self {
            message: message.into(),
            pos,
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "parse error at byte {}: {}", self.pos, self.message)
    }
}

impl std::error::Error for ParseError {}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn err<T>(&self, msg: impl Into<String>) -> Result<T, ParseError> {
        Err(ParseError::new(msg, self.pos))
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    fn advance(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn skip_ws(&mut self) -> Result<(), ParseError> {
        loop {
            while let Some(b) = self.peek() {
                if b.is_ascii_whitespace() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.peek() == Some(b'-') && self.peek_at(1) == Some(b'-') {
                self.pos += 2;
                while let Some(b) = self.peek() {
                    self.pos += 1;
                    if b == b'\n' {
                        break;
                    }
                }
            } else if self.peek() == Some(b'{') && self.peek_at(1) == Some(b'-') {
                self.pos += 2;
                let mut depth = 1usize;
                while depth > 0 {
                    if self.pos >= self.bytes.len() {
                        return self.err("unterminated block comment");
                    }
                    if self.peek() == Some(b'{') && self.peek_at(1) == Some(b'-') {
                        depth += 1;
                        self.pos += 2;
                    } else if self.peek() == Some(b'-') && self.peek_at(1) == Some(b'}') {
                        depth -= 1;
                        self.pos += 2;
                    } else {
                        self.pos += 1;
                    }
                }
            } else {
                break;
            }
        }
        Ok(())
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), ParseError> {
        self.skip_ws()?;
        match self.peek() {
            Some(b) if b == expected => {
                self.pos += 1;
                Ok(())
            }
            Some(b) => self.err(format!(
                "expected '{}', found '{}'",
                expected as char, b as char
            )),
            None => self.err(format!("expected '{}', found EOF", expected as char)),
        }
    }

    fn parse_ident(&mut self) -> Result<String, ParseError> {
        self.skip_ws()?;
        let start = self.pos;
        match self.peek() {
            Some(b) if b.is_ascii_alphabetic() || b == b'_' => {
                self.pos += 1;
            }
            _ => return self.err("expected identifier"),
        }
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'\'' | b'-' | b'$' | b'~') {
                self.pos += 1;
            } else {
                break;
            }
        }
        Ok(self.src[start..self.pos].to_owned())
    }

    fn parse_u32(&mut self) -> Result<u32, ParseError> {
        self.skip_ws()?;
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return self.err("expected unsigned integer");
        }
        self.src[start..self.pos]
            .parse::<u32>()
            .map_err(|e| ParseError::new(format!("invalid u32: {e}"), start))
    }

    fn parse_u64(&mut self) -> Result<u64, ParseError> {
        self.skip_ws()?;
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return self.err("expected u64");
        }
        self.src[start..self.pos]
            .parse::<u64>()
            .map_err(|e| ParseError::new(format!("invalid u64: {e}"), start))
    }

    fn parse_bigint(&mut self) -> Result<BigInt, ParseError> {
        self.skip_ws()?;
        let start = self.pos;
        if matches!(self.peek(), Some(b'-' | b'+')) {
            self.pos += 1;
        }
        let digit_start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == digit_start {
            return self.err("expected integer literal");
        }
        BigInt::from_str(&self.src[start..self.pos])
            .map_err(|e| ParseError::new(format!("invalid integer: {e}"), start))
    }

    fn parse_bytestring(&mut self) -> Result<Vec<u8>, ParseError> {
        self.skip_ws()?;
        self.expect_byte(b'#')?;
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_hexdigit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        let hex = &self.src[start..self.pos];
        decode_hex_bytes(hex, start)
    }

    fn parse_0x_hex(&mut self, expected_bytes: usize) -> Result<Vec<u8>, ParseError> {
        self.skip_ws()?;
        let start = self.pos;
        if self.peek() != Some(b'0') || !matches!(self.peek_at(1), Some(b'x' | b'X')) {
            return self.err("expected 0x-prefixed hex literal");
        }
        self.pos += 2;
        let hex_start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_hexdigit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        let hex = &self.src[hex_start..self.pos];
        if hex.len() != expected_bytes * 2 {
            return Err(ParseError::new(
                format!(
                    "expected {} hex chars after 0x, found {}",
                    expected_bytes * 2,
                    hex.len()
                ),
                start,
            ));
        }
        decode_hex_bytes(hex, hex_start)
    }

    fn parse_string_lit(&mut self) -> Result<String, ParseError> {
        self.skip_ws()?;
        self.expect_byte(b'"')?;
        let mut out = String::new();
        loop {
            match self.advance() {
                Some(b'"') => return Ok(out),
                Some(b'\\') => {
                    let esc_pos = self.pos;
                    let next = self
                        .advance()
                        .ok_or_else(|| ParseError::new("unterminated string escape", esc_pos))?;
                    match next {
                        b'a' => out.push('\x07'),
                        b'b' => out.push('\x08'),
                        b'f' => out.push('\x0c'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'v' => out.push('\x0b'),
                        b'\\' => out.push('\\'),
                        b'"' => out.push('"'),
                        b'\'' => out.push('\''),
                        b'&' => {} // Haskell empty string gap
                        b'x' => {
                            let start = self.pos;
                            while let Some(b) = self.peek() {
                                if b.is_ascii_hexdigit() {
                                    self.pos += 1;
                                } else {
                                    break;
                                }
                            }
                            if self.pos == start {
                                return self.err("expected hex digits after \\x");
                            }
                            let code = u32::from_str_radix(&self.src[start..self.pos], 16)
                                .map_err(|e| ParseError::new(format!("invalid \\x escape: {e}"), start))?;
                            let ch = char::from_u32(code).ok_or_else(|| {
                                ParseError::new("invalid Unicode scalar in \\x escape", start)
                            })?;
                            out.push(ch);
                        }
                        b'o' => {
                            let start = self.pos;
                            while let Some(b) = self.peek() {
                                if (b'0'..=b'7').contains(&b) {
                                    self.pos += 1;
                                } else {
                                    break;
                                }
                            }
                            if self.pos == start {
                                return self.err("expected octal digits after \\o");
                            }
                            let code = u32::from_str_radix(&self.src[start..self.pos], 8)
                                .map_err(|e| ParseError::new(format!("invalid \\o escape: {e}"), start))?;
                            let ch = char::from_u32(code).ok_or_else(|| {
                                ParseError::new("invalid Unicode scalar in \\o escape", start)
                            })?;
                            out.push(ch);
                        }
                        b'0'..=b'9' => {
                            let start = self.pos - 1;
                            while let Some(b) = self.peek() {
                                if b.is_ascii_digit() {
                                    self.pos += 1;
                                } else {
                                    break;
                                }
                            }
                            let code = self.src[start..self.pos].parse::<u32>().map_err(|e| {
                                ParseError::new(format!("invalid decimal escape: {e}"), start)
                            })?;
                            let ch = char::from_u32(code).ok_or_else(|| {
                                ParseError::new("invalid Unicode scalar in decimal escape", start)
                            })?;
                            out.push(ch);
                        }
                        b'^' => {
                            let ctrl = self.advance().ok_or_else(|| {
                                ParseError::new("unterminated \\^ control escape", self.pos)
                            })?;
                            if (b'@'..=b'_').contains(&ctrl) {
                                out.push((ctrl - b'@') as char);
                            } else {
                                return self.err("invalid \\^ control character");
                            }
                        }
                        b if b.is_ascii_whitespace() => {
                            while let Some(w) = self.peek() {
                                if w.is_ascii_whitespace() {
                                    self.pos += 1;
                                } else {
                                    break;
                                }
                            }
                            if self.advance() != Some(b'\\') {
                                return self.err("unterminated Haskell string gap");
                            }
                        }
                        first => {
                            // Try Haskell ASCII control mnemonic (e.g. \NUL, \DEL, \SOH)
                            let rest = &self.src[esc_pos..];
                            const MNEMONICS: [(&str, char); 34] = [
                                ("NUL", '\x00'),
                                ("SOH", '\x01'),
                                ("STX", '\x02'),
                                ("ETX", '\x03'),
                                ("EOT", '\x04'),
                                ("ENQ", '\x05'),
                                ("ACK", '\x06'),
                                ("BEL", '\x07'),
                                ("DLE", '\x10'),
                                ("DC1", '\x11'),
                                ("DC2", '\x12'),
                                ("DC3", '\x13'),
                                ("DC4", '\x14'),
                                ("NAK", '\x15'),
                                ("SYN", '\x16'),
                                ("ETB", '\x17'),
                                ("CAN", '\x18'),
                                ("SUB", '\x1a'),
                                ("ESC", '\x1b'),
                                ("DEL", '\x7f'),
                                ("BS", '\x08'),
                                ("HT", '\x09'),
                                ("LF", '\x0a'),
                                ("VT", '\x0b'),
                                ("FF", '\x0c'),
                                ("CR", '\x0d'),
                                ("SO", '\x0e'),
                                ("SI", '\x0f'),
                                ("EM", '\x19'),
                                ("FS", '\x1c'),
                                ("GS", '\x1d'),
                                ("RS", '\x1e'),
                                ("US", '\x1f'),
                                ("SP", ' '),
                            ];
                            let mut matched = None;
                            for (name, ch) in MNEMONICS {
                                if rest.starts_with(name) {
                                    matched = Some((name.len(), ch));
                                    break;
                                }
                            }
                            if let Some((len, ch)) = matched {
                                self.pos = esc_pos + len;
                                out.push(ch);
                            } else {
                                return self.err(format!(
                                    "unknown string escape '\\{}'",
                                    first as char
                                ));
                            }
                        }
                    }
                }
                Some(_) => {
                    let start = self.pos - 1;
                    while !self.src.is_char_boundary(self.pos) && self.pos < self.bytes.len() {
                        self.pos += 1;
                    }
                    let ch = self.src[start..self.pos]
                        .chars()
                        .next()
                        .ok_or_else(|| ParseError::new("invalid UTF-8 in string", start))?;
                    out.push(ch);
                }
                None => return self.err("unterminated string literal"),
            }
        }
    }

    fn parse_version(&mut self) -> Result<Version, ParseError> {
        let major = self.parse_u32()?;
        self.expect_byte(b'.')?;
        let minor = self.parse_u32()?;
        self.expect_byte(b'.')?;
        let patch = self.parse_u32()?;
        Ok(Version(major, minor, patch))
    }

    fn parse_program(&mut self) -> Result<Program, ParseError> {
        self.expect_byte(b'(')?;
        let kw = self.parse_ident()?;
        if kw != "program" {
            return self.err(format!("expected 'program', found '{kw}'"));
        }
        let version = self.parse_version()?;
        let term = self.parse_term(version)?;
        self.expect_byte(b')')?;
        self.skip_ws()?;
        if self.pos != self.bytes.len() {
            return self.err("unexpected trailing tokens after program");
        }
        Ok(Program { version, term })
    }

    fn parse_term(&mut self, version: Version) -> Result<Term, ParseError> {
        self.skip_ws()?;
        match self.peek() {
            Some(b'(') => {
                self.pos += 1;
                let kw = self.parse_ident()?;
                let term = match kw.as_str() {
                    "lam" => {
                        let param = self.parse_ident()?;
                        let body = self.parse_term(version)?;
                        Term::Lam {
                            param,
                            body: Box::new(body),
                        }
                    }
                    "delay" => {
                        let inner = self.parse_term(version)?;
                        Term::Delay(Box::new(inner))
                    }
                    "force" => {
                        let inner = self.parse_term(version)?;
                        Term::Force(Box::new(inner))
                    }
                    "error" => Term::Error,
                    "builtin" => {
                        let name = self.parse_ident()?;
                        let b = Builtin::from_name(&name).ok_or_else(|| {
                            ParseError::new(format!("unknown builtin '{name}'"), self.pos)
                        })?;
                        Term::Builtin(b)
                    }
                    "con" => {
                        let ty = self.parse_type()?;
                        let c = self.parse_constant(&ty)?;
                        Term::Constant(c)
                    }
                    "constr" => {
                        if version < Version(1, 1, 0) {
                            return self.err("constr is only valid in UPLC >= 1.1.0");
                        }
                        let tag = self.parse_u64()?;
                        let mut fields = Vec::new();
                        loop {
                            self.skip_ws()?;
                            if self.peek() == Some(b')') {
                                break;
                            }
                            fields.push(self.parse_term(version)?);
                        }
                        Term::Constr { tag, fields }
                    }
                    "case" => {
                        if version < Version(1, 1, 0) {
                            return self.err("case is only valid in UPLC >= 1.1.0");
                        }
                        let scrutinee = self.parse_term(version)?;
                        let mut branches = Vec::new();
                        loop {
                            self.skip_ws()?;
                            if self.peek() == Some(b')') {
                                break;
                            }
                            branches.push(self.parse_term(version)?);
                        }
                        Term::Case {
                            scrutinee: Box::new(scrutinee),
                            branches,
                        }
                    }
                    other => {
                        return self.err(format!("unknown term constructor '{other}'"));
                    }
                };
                self.expect_byte(b')')?;
                Ok(term)
            }
            Some(b'[') => {
                self.pos += 1;
                let mut acc = self.parse_term(version)?;
                loop {
                    self.skip_ws()?;
                    if self.peek() == Some(b']') {
                        self.pos += 1;
                        return Ok(acc);
                    }
                    let arg = self.parse_term(version)?;
                    acc = Term::Apply(Box::new(acc), Box::new(arg));
                }
            }
            Some(_) => {
                let name = self.parse_ident()?;
                Ok(Term::Var(Name::named(name)))
            }
            None => self.err("unexpected EOF while parsing term"),
        }
    }

    fn parse_type(&mut self) -> Result<Type, ParseError> {
        self.skip_ws()?;
        if self.peek() == Some(b'(') {
            self.pos += 1;
            let kw = self.parse_ident()?;
            let ty = match kw.as_str() {
                "list" => {
                    let inner = self.parse_type()?;
                    Type::List(Box::new(inner))
                }
                "array" => {
                    let inner = self.parse_type()?;
                    Type::Array(Box::new(inner))
                }
                "pair" => {
                    let a = self.parse_type()?;
                    let b = self.parse_type()?;
                    Type::Pair(Box::new(a), Box::new(b))
                }
                other => return self.err(format!("unknown compound type '{other}'")),
            };
            self.expect_byte(b')')?;
            Ok(ty)
        } else {
            let kw = self.parse_ident()?;
            match kw.as_str() {
                "integer" => Ok(Type::Integer),
                "bytestring" => Ok(Type::ByteString),
                "string" => Ok(Type::String),
                "unit" => Ok(Type::Unit),
                "bool" => Ok(Type::Bool),
                "data" => Ok(Type::Data),
                "bls12_381_G1_element" => Ok(Type::Bls12_381G1Element),
                "bls12_381_G2_element" => Ok(Type::Bls12_381G2Element),
                "bls12_381_mlresult" => Ok(Type::Bls12_381MlResult),
                "value" => Ok(Type::Value),
                other => self.err(format!("unknown primitive type '{other}'")),
            }
        }
    }

    fn parse_bracketed_constants(&mut self, inner: &Type) -> Result<Vec<Constant>, ParseError> {
        self.expect_byte(b'[')?;
        let mut items = Vec::new();
        self.skip_ws()?;
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(items);
        }
        loop {
            items.push(self.parse_constant(inner)?);
            self.skip_ws()?;
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                _ => return self.err("expected ',' or ']' in sequence constant"),
            }
        }
        Ok(items)
    }

    fn parse_constant(&mut self, ty: &Type) -> Result<Constant, ParseError> {
        self.skip_ws()?;
        match ty {
            Type::Integer => Ok(Constant::Integer(self.parse_bigint()?)),
            Type::ByteString => Ok(Constant::ByteString(self.parse_bytestring()?)),
            Type::String => Ok(Constant::String(self.parse_string_lit()?)),
            Type::Unit => {
                self.expect_byte(b'(')?;
                self.expect_byte(b')')?;
                Ok(Constant::Unit)
            }
            Type::Bool => {
                let kw = self.parse_ident()?;
                match kw.as_str() {
                    "True" => Ok(Constant::Bool(true)),
                    "False" => Ok(Constant::Bool(false)),
                    other => self.err(format!("expected True or False, found '{other}'")),
                }
            }
            Type::List(inner) => {
                let items = self.parse_bracketed_constants(inner)?;
                Ok(Constant::ProtoList((**inner).clone(), items))
            }
            Type::Array(inner) => {
                let items = self.parse_bracketed_constants(inner)?;
                Ok(Constant::Array((**inner).clone(), items))
            }
            Type::Pair(a, b) => {
                self.expect_byte(b'(')?;
                let first = self.parse_constant(a)?;
                self.expect_byte(b',')?;
                let second = self.parse_constant(b)?;
                self.expect_byte(b')')?;
                Ok(Constant::ProtoPair(
                    (**a).clone(),
                    (**b).clone(),
                    Box::new(first),
                    Box::new(second),
                ))
            }
            Type::Data => Ok(Constant::Data(self.parse_plutus_data()?)),
            Type::Bls12_381G1Element => {
                let pos = self.pos;
                let bytes = self.parse_0x_hex(48)?;
                let g1 = BlsG1::from_compressed(&bytes)
                    .map_err(|e| ParseError::new(format!("invalid G1 constant: {e}"), pos))?;
                Ok(Constant::Bls12_381G1(g1))
            }
            Type::Bls12_381G2Element => {
                let pos = self.pos;
                let bytes = self.parse_0x_hex(96)?;
                let g2 = BlsG2::from_compressed(&bytes)
                    .map_err(|e| ParseError::new(format!("invalid G2 constant: {e}"), pos))?;
                Ok(Constant::Bls12_381G2(g2))
            }
            Type::Bls12_381MlResult => self.err("bls12_381_mlresult cannot be parsed as a constant"),
            Type::Value => {
                let pos = self.pos;
                let val = self.parse_value_literal()?;
                PlutusValue::from_entries(val)
                    .map(Constant::Value)
                    .map_err(|e| ParseError::new(e, pos))
            }
        }
    }

    fn parse_value_literal(&mut self) -> Result<Vec<(Vec<u8>, Vec<(Vec<u8>, BigInt)>)>, ParseError> {
        self.expect_byte(b'[')?;
        let mut outer = Vec::new();
        self.skip_ws()?;
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(outer);
        }
        loop {
            self.expect_byte(b'(')?;
            let cs = self.parse_bytestring()?;
            self.expect_byte(b',')?;
            self.expect_byte(b'[')?;
            let mut inner = Vec::new();
            self.skip_ws()?;
            if self.peek() != Some(b']') {
                loop {
                    self.expect_byte(b'(')?;
                    let tn = self.parse_bytestring()?;
                    self.expect_byte(b',')?;
                    let qty = self.parse_bigint()?;
                    self.expect_byte(b')')?;
                    inner.push((tn, qty));
                    self.skip_ws()?;
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b']') => break,
                        _ => return self.err("expected ',' or ']' in value token list"),
                    }
                }
            }
            self.expect_byte(b']')?;
            self.expect_byte(b')')?;
            outer.push((cs, inner));
            self.skip_ws()?;
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                _ => return self.err("expected ',' or ']' in value outer list"),
            }
        }
        Ok(outer)
    }

    fn parse_plutus_data(&mut self) -> Result<PlutusData, ParseError> {
        self.skip_ws()?;
        let has_parens = if self.peek() == Some(b'(') {
            self.pos += 1;
            true
        } else {
            false
        };
        let kw = self.parse_ident()?;
        let data = match kw.as_str() {
            "Constr" => {
                let tag = self.parse_u64()?;
                self.expect_byte(b'[')?;
                let mut fields = Vec::new();
                self.skip_ws()?;
                if self.peek() == Some(b']') {
                    self.pos += 1;
                } else {
                    loop {
                        fields.push(self.parse_plutus_data()?);
                        self.skip_ws()?;
                        match self.peek() {
                            Some(b',') => self.pos += 1,
                            Some(b']') => {
                                self.pos += 1;
                                break;
                            }
                            _ => return self.err("expected ',' or ']' in Constr Data"),
                        }
                    }
                }
                PlutusData::Constr(tag, fields)
            }
            "Map" => {
                self.expect_byte(b'[')?;
                let mut entries = Vec::new();
                self.skip_ws()?;
                if self.peek() == Some(b']') {
                    self.pos += 1;
                } else {
                    loop {
                        self.expect_byte(b'(')?;
                        let k = self.parse_plutus_data()?;
                        self.expect_byte(b',')?;
                        let v = self.parse_plutus_data()?;
                        self.expect_byte(b')')?;
                        entries.push((k, v));
                        self.skip_ws()?;
                        match self.peek() {
                            Some(b',') => self.pos += 1,
                            Some(b']') => {
                                self.pos += 1;
                                break;
                            }
                            _ => return self.err("expected ',' or ']' in Map Data"),
                        }
                    }
                }
                PlutusData::Map(entries)
            }
            "List" => {
                self.expect_byte(b'[')?;
                let mut items = Vec::new();
                self.skip_ws()?;
                if self.peek() == Some(b']') {
                    self.pos += 1;
                } else {
                    loop {
                        items.push(self.parse_plutus_data()?);
                        self.skip_ws()?;
                        match self.peek() {
                            Some(b',') => self.pos += 1,
                            Some(b']') => {
                                self.pos += 1;
                                break;
                            }
                            _ => return self.err("expected ',' or ']' in List Data"),
                        }
                    }
                }
                PlutusData::List(items)
            }
            "I" => PlutusData::Integer(self.parse_bigint()?),
            "B" => PlutusData::Bytes(self.parse_bytestring()?),
            other => return self.err(format!("unknown PlutusData constructor '{other}'")),
        };
        if has_parens {
            self.expect_byte(b')')?;
        }
        Ok(data)
    }
}

fn decode_hex_bytes(hex: &str, start: usize) -> Result<Vec<u8>, ParseError> {
    if !hex.len().is_multiple_of(2) {
        return Err(ParseError::new("odd number of hex digits", start));
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    for chunk in hex.as_bytes().chunks_exact(2) {
        let s = std::str::from_utf8(chunk).unwrap();
        let byte = u8::from_str_radix(s, 16)
            .map_err(|e| ParseError::new(format!("invalid hex byte: {e}"), start))?;
        out.push(byte);
    }
    Ok(out)
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.0, self.1, self.2).cmp(&(other.0, other.1, other.2))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

pub fn parse_program(src: &str) -> Result<Program, ParseError> {
    let mut parser = Parser::new(src);
    let mut prog = parser.parse_program()?;
    resolve_names(&mut prog.term);
    Ok(prog)
}

pub fn parse_term(src: &str) -> Result<Term, ParseError> {
    let mut parser = Parser::new(src);
    let mut term = parser.parse_term(Version(1, 1, 0))?;
    parser.skip_ws()?;
    if parser.pos != parser.bytes.len() {
        return parser.err("unexpected trailing tokens after term");
    }
    resolve_names(&mut term);
    Ok(term)
}

pub fn resolve_names(term: &mut Term) {
    let mut scope = Vec::new();
    resolve_term(term, &mut scope);
}

fn resolve_term(term: &mut Term, scope: &mut Vec<String>) {
    match term {
        Term::Var(name) => {
            if name.index == 0
                && let Some(rev_idx) = scope.iter().rev().position(|n| n == &name.text)
            {
                name.index = rev_idx + 1;
            }
        }
        Term::Delay(inner) | Term::Force(inner) => resolve_term(inner, scope),
        Term::Lam { param, body } => {
            scope.push(param.clone());
            resolve_term(body, scope);
            scope.pop();
        }
        Term::Apply(f, a) => {
            resolve_term(f, scope);
            resolve_term(a, scope);
        }
        Term::Constant(_) | Term::Error | Term::Builtin(_) => {}
        Term::Constr { fields, .. } => {
            for field in fields {
                resolve_term(field, scope);
            }
        }
        Term::Case {
            scrutinee,
            branches,
        } => {
            resolve_term(scrutinee, scope);
            for branch in branches {
                resolve_term(branch, scope);
            }
        }
    }
}
