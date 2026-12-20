use num_bigint::{BigInt, Sign};
use num_traits::{Signed, ToPrimitive, Zero};
use std::fmt;

use crate::ast::{Builtin, Constant, Name, PlutusData, PlutusValue, Program, Term, Type, Version};
use crate::runtime::{MAX_FIXNUM, MIN_FIXNUM};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatError {
    pub message: String,
}

impl FlatError {
    pub fn new(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
        }
    }
}

impl fmt::Display for FlatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "flat decode error: {}", self.message)
    }
}

impl std::error::Error for FlatError {}

pub(crate) struct BitReader<'a> {
    bytes: &'a [u8],
    byte_pos: usize,
    buf: u64,
    bits: u32,
}

impl<'a> BitReader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            byte_pos: 0,
            buf: 0,
            bits: 0,
        }
    }

    #[inline(always)]
    fn refill(&mut self, need: u32) -> Result<(), FlatError> {
        if self.bits >= need {
            return Ok(());
        }
        if self.byte_pos + 8 <= self.bytes.len() {
            // `self.bits < need <= 56`, so `avail_bytes` is in `1..=8`.
            let avail_bytes = (64 - self.bits) >> 3;
            let shift = 64 - (avail_bytes << 3);
            let w = u64::from_be_bytes(unsafe {
                *(self.bytes.as_ptr().add(self.byte_pos) as *const [u8; 8])
            });
            let masked = if shift == 0 { w } else { w >> shift };
            self.buf |= masked << (shift - self.bits);
            self.byte_pos += avail_bytes as usize;
            self.bits += avail_bytes << 3;
            if self.bits >= need {
                return Ok(());
            }
        } else {
            while self.bits <= 56 && self.byte_pos < self.bytes.len() {
                self.buf |= (self.bytes[self.byte_pos] as u64) << (56 - self.bits);
                self.byte_pos += 1;
                self.bits += 8;
            }
            if self.bits >= need {
                return Ok(());
            }
        }
        Err(FlatError::new("unexpected EOF reading bits"))
    }

    #[inline(always)]
    pub(crate) fn read_bit(&mut self) -> Result<bool, FlatError> {
        if self.bits == 0 {
            self.refill(1)?;
        }
        let bit = (self.buf >> 63) != 0;
        self.buf <<= 1;
        self.bits -= 1;
        Ok(bit)
    }

    #[inline(always)]
    pub(crate) fn read_bits(&mut self, n: usize) -> Result<u64, FlatError> {
        debug_assert!(n <= 56);
        let n32 = n as u32;
        if n32 == 0 {
            return Ok(0);
        }
        if self.bits < n32 {
            self.refill(n32)?;
        }
        let val = self.buf >> (64 - n32);
        self.buf <<= n32;
        self.bits -= n32;
        Ok(val)
    }

    #[inline(always)]
    pub(crate) fn read_u8(&mut self) -> Result<u8, FlatError> {
        Ok(self.read_bits(8)? as u8)
    }

    /// Reads Flat filler: `0*1` up to byte boundary.
    #[inline(always)]
    pub(crate) fn skip_filler(&mut self) -> Result<(), FlatError> {
        let rem = self.bits & 7;
        let need = if rem == 0 { 8 } else { rem };
        let val = self.read_bits(need as usize)?;
        if val != 1 {
            return Err(FlatError::new("invalid Flat filler"));
        }
        Ok(())
    }

    #[inline(always)]
    pub(crate) fn read_varuint_u64(&mut self) -> Result<u64, FlatError> {
        let mut acc = 0u64;
        let mut shift = 0u32;
        loop {
            let byte = self.read_u8()?;
            let low = (byte & 0x7f) as u64;
            if shift >= 64 {
                return Err(FlatError::new("varint u64 overflow"));
            }
            acc |= low << shift;
            if (byte & 0x80) == 0 {
                return Ok(acc);
            }
            shift += 7;
        }
    }

    #[inline]
    pub(crate) fn read_int_or_fixnum(&mut self) -> Result<Result<i64, BigInt>, FlatError> {
        let mut acc = 0u64;
        let mut shift = 0u32;
        loop {
            let byte = self.read_u8()?;
            let low = (byte & 0x7f) as u64;
            if shift <= 56 {
                acc |= low << shift;
                if (byte & 0x80) == 0 {
                    // Un-zigzag in 64-bit signed space
                    let signed = ((acc >> 1) as i64) ^ -((acc & 1) as i64);
                    if (MIN_FIXNUM..=MAX_FIXNUM).contains(&signed) {
                        return Ok(Ok(signed));
                    }
                    return Ok(Err(BigInt::from(signed)));
                }
                shift += 7;
            } else {
                let mut unsigned = BigInt::from(acc) | (BigInt::from(low) << shift);
                if (byte & 0x80) != 0 {
                    shift += 7;
                    loop {
                        let b = self.read_u8()?;
                        unsigned |= BigInt::from(b & 0x7f) << shift;
                        if (b & 0x80) == 0 {
                            break;
                        }
                        shift += 7;
                    }
                }
                let one = BigInt::from(1u8);
                let big = if (&unsigned & &one).is_zero() {
                    unsigned >> 1
                } else {
                    let s: BigInt = (unsigned + 1u8) >> 1;
                    -s
                };
                return Ok(Err(big));
            }
        }
    }

    #[inline]
    pub(crate) fn read_bigint(&mut self) -> Result<BigInt, FlatError> {
        match self.read_int_or_fixnum()? {
            Ok(n) => Ok(BigInt::from(n)),
            Err(b) => Ok(b),
        }
    }

    #[inline]
    pub(crate) fn read_bytes(&mut self) -> Result<Vec<u8>, FlatError> {
        self.skip_filler()?;
        // Align byte_pos back to byte boundary
        debug_assert!(self.bits.is_multiple_of(8));
        self.byte_pos -= (self.bits >> 3) as usize;
        self.bits = 0;
        self.buf = 0;

        let len0 = *self
            .bytes
            .get(self.byte_pos)
            .ok_or_else(|| FlatError::new("unexpected EOF in bytestring chunk"))?
            as usize;
        self.byte_pos += 1;
        if len0 == 0 {
            return Ok(Vec::new());
        }
        let end0 = self.byte_pos + len0;
        if end0 > self.bytes.len() {
            return Err(FlatError::new("bytestring chunk exceeds buffer"));
        }
        // Fast path: single chunk followed by 0 terminator byte
        if let Some(&0) = self.bytes.get(end0) {
            let out = self.bytes[self.byte_pos..end0].to_vec();
            self.byte_pos = end0 + 1;
            return Ok(out);
        }

        let mut out = Vec::with_capacity(len0 * 2);
        out.extend_from_slice(&self.bytes[self.byte_pos..end0]);
        self.byte_pos = end0;
        loop {
            let len = *self
                .bytes
                .get(self.byte_pos)
                .ok_or_else(|| FlatError::new("unexpected EOF in bytestring chunk"))?
                as usize;
            self.byte_pos += 1;
            if len == 0 {
                break;
            }
            let end = self.byte_pos + len;
            if end > self.bytes.len() {
                return Err(FlatError::new("bytestring chunk exceeds buffer"));
            }
            out.extend_from_slice(&self.bytes[self.byte_pos..end]);
            self.byte_pos = end;
        }
        Ok(out)
    }

    pub(crate) fn read_list_with<T>(
        &mut self,
        mut f: impl FnMut(&mut Self) -> Result<T, FlatError>,
    ) -> Result<Vec<T>, FlatError> {
        let mut items = Vec::new();
        while self.read_bit()? {
            items.push(f(self)?);
        }
        Ok(items)
    }
}

struct BitWriter {
    bytes: Vec<u8>,
    current: u8,
    bits_used: u8,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            current: 0,
            bits_used: 0,
        }
    }

    fn write_bit(&mut self, bit: bool) {
        self.current = (self.current << 1) | (bit as u8);
        self.bits_used += 1;
        if self.bits_used == 8 {
            self.bytes.push(self.current);
            self.current = 0;
            self.bits_used = 0;
        }
    }

    fn write_bits(&mut self, val: u64, n: usize) {
        for i in (0..n).rev() {
            self.write_bit(((val >> i) & 1) != 0);
        }
    }

    fn write_u8(&mut self, b: u8) {
        self.write_bits(b as u64, 8);
    }

    fn write_filler(&mut self) {
        let zeros = 7 - self.bits_used;
        for _ in 0..zeros {
            self.write_bit(false);
        }
        self.write_bit(true);
    }

    fn write_varuint_u64(&mut self, mut val: u64) {
        loop {
            let mut b = (val & 0x7f) as u8;
            val >>= 7;
            if val != 0 {
                b |= 0x80;
            }
            self.write_u8(b);
            if val == 0 {
                break;
            }
        }
    }

    fn write_varuint_bigint(&mut self, mut val: BigInt) {
        let mask = BigInt::from(0x7fu8);
        loop {
            let low = (&val & &mask).to_u8().unwrap();
            val >>= 7;
            let mut b = low;
            if !val.is_zero() {
                b |= 0x80;
            }
            self.write_u8(b);
            if val.is_zero() {
                break;
            }
        }
    }

    fn write_bigint(&mut self, n: &BigInt) {
        let unsigned = if !n.is_negative() {
            n << 1
        } else {
            ((-n) << 1) - 1u8
        };
        self.write_varuint_bigint(unsigned);
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        self.write_filler();
        for chunk in bytes.chunks(255) {
            self.bytes.push(chunk.len() as u8);
            self.bytes.extend_from_slice(chunk);
        }
        self.bytes.push(0);
    }

    fn finish(mut self) -> Vec<u8> {
        self.write_filler();
        self.bytes
    }
}

/// Decode a flat program. Runs on a dedicated 64 MiB-stack thread: term
/// decoding recurses along let/Apply chains that generated programs nest
/// thousands deep, overflowing default 2 MiB test-thread stacks.
pub fn decode_program(bytes: &[u8]) -> Result<Program, FlatError> {
    // wasm32 has no threads; the host links a large stack instead.
    #[cfg(target_arch = "wasm32")]
    {
        return decode_program_inner(bytes);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        const STACK_BYTES: usize = 64 * 1024 * 1024;
        return std::thread::scope(|scope| {
            match std::thread::Builder::new()
                .stack_size(STACK_BYTES)
                .spawn_scoped(scope, || decode_program_inner(bytes))
            {
                Ok(handle) => match handle.join() {
                    Ok(result) => result,
                    Err(panic) => std::panic::resume_unwind(panic),
                },
                Err(e) => Err(FlatError::new(format!(
                    "cannot spawn decode thread: {e}"
                ))),
            }
        });
    }
}

fn decode_program_inner(bytes: &[u8]) -> Result<Program, FlatError> {
    let mut reader = BitReader::new(bytes);
    let major = reader.read_varuint_u64()? as u32;
    let minor = reader.read_varuint_u64()? as u32;
    let patch = reader.read_varuint_u64()? as u32;
    let term = decode_term(&mut reader)?;
    reader.skip_filler()?;
    Ok(Program {
        version: Version(major, minor, patch),
        term,
    })
}

fn decode_term(r: &mut BitReader<'_>) -> Result<Term, FlatError> {
    let tag = r.read_bits(4)? as u8;
    match tag {
        0 => {
            let idx = r.read_varuint_u64()? as usize;
            if idx == 0 {
                return Err(FlatError::new("De Bruijn index 0 is invalid"));
            }
            Ok(Term::Var(Name::debruijn(idx)))
        }
        1 => Ok(Term::Delay(Box::new(decode_term(r)?))),
        2 => {
            let body = decode_term(r)?;
            Ok(Term::Lam {
                param: String::from("_"),
                body: Box::new(body),
            })
        }
        3 => {
            let f = decode_term(r)?;
            let a = decode_term(r)?;
            Ok(Term::Apply(Box::new(f), Box::new(a)))
        }
        4 => Ok(Term::Constant(decode_constant(r)?)),
        5 => Ok(Term::Force(Box::new(decode_term(r)?))),
        6 => Ok(Term::Error),
        7 => {
            let btag = r.read_bits(7)? as u8;
            let b = if btag == 127 {
                let ext = r.read_varuint_u64()?;
                let ext_id = u32::try_from(ext).map_err(|_| {
                    FlatError::new(format!("extended builtin ext_id {ext} out of range"))
                })?;
                Builtin::from_ext_id(ext_id).ok_or_else(|| {
                    FlatError::new(format!("unknown extended builtin ext_id {ext_id}"))
                })?
            } else {
                Builtin::from_flat_tag(btag)
                    .ok_or_else(|| FlatError::new(format!("unknown builtin flat tag {btag}")))?
            };
            Ok(Term::Builtin(b))
        }
        8 => {
            let ctor_tag = r.read_varuint_u64()?;
            let fields = r.read_list_with(decode_term)?;
            Ok(Term::Constr {
                tag: ctor_tag,
                fields,
            })
        }
        9 => {
            let scrutinee = decode_term(r)?;
            let branches = r.read_list_with(decode_term)?;
            Ok(Term::Case {
                scrutinee: Box::new(scrutinee),
                branches,
            })
        }
        other => Err(FlatError::new(format!("unknown term flat tag {other}"))),
    }
}

pub(crate) fn decode_flat_type(r: &mut BitReader<'_>) -> Result<Type, FlatError> {
    let mut tags = [0u8; 32];
    let mut len = 0usize;
    while r.read_bit()? {
        if len >= tags.len() {
            return Err(FlatError::new("type tag list too deep"));
        }
        tags[len] = r.read_bits(4)? as u8;
        len += 1;
    }
    let mut pos = 0;
    let ty = decode_type_tags(&tags[..len], &mut pos)?;
    if pos != len {
        return Err(FlatError::new("trailing constant type tags"));
    }
    Ok(ty)
}

fn decode_type_tags(tags: &[u8], pos: &mut usize) -> Result<Type, FlatError> {
    let t = *tags
        .get(*pos)
        .ok_or_else(|| FlatError::new("truncated constant type tags"))?;
    *pos += 1;
    match t {
        0 => Ok(Type::Integer),
        1 => Ok(Type::ByteString),
        2 => Ok(Type::String),
        3 => Ok(Type::Unit),
        4 => Ok(Type::Bool),
        5 => {
            let elem = decode_type_tags(tags, pos)?;
            Ok(Type::List(Box::new(elem)))
        }
        7 => {
            let head = *tags
                .get(*pos)
                .ok_or_else(|| FlatError::new("truncated TypeApply in type tags"))?;
            match head {
                5 => {
                    *pos += 1;
                    let elem = decode_type_tags(tags, pos)?;
                    Ok(Type::List(Box::new(elem)))
                }
                12 => {
                    *pos += 1;
                    let elem = decode_type_tags(tags, pos)?;
                    Ok(Type::Array(Box::new(elem)))
                }
                7 => {
                    *pos += 1;
                    let pair_tag = *tags
                        .get(*pos)
                        .ok_or_else(|| FlatError::new("truncated Pair in type tags"))?;
                    if pair_tag != 6 {
                        return Err(FlatError::new(format!(
                            "expected ProtoPair (6), found {pair_tag}"
                        )));
                    }
                    *pos += 1;
                    let a = decode_type_tags(tags, pos)?;
                    let b = decode_type_tags(tags, pos)?;
                    Ok(Type::Pair(Box::new(a), Box::new(b)))
                }
                other => Err(FlatError::new(format!(
                    "unexpected type operator after TypeApply: {other}"
                ))),
            }
        }
        8 => Ok(Type::Data),
        9 => Ok(Type::Bls12_381G1Element),
        10 => Ok(Type::Bls12_381G2Element),
        11 => Ok(Type::Bls12_381MlResult),
        12 => {
            let elem = decode_type_tags(tags, pos)?;
            Ok(Type::Array(Box::new(elem)))
        }
        13 => Ok(Type::Value),
        other => Err(FlatError::new(format!("unknown constant type tag {other}"))),
    }
}

fn decode_constant(r: &mut BitReader<'_>) -> Result<Constant, FlatError> {
    let ty = decode_flat_type(r)?;
    decode_constant_value(r, &ty)
}

pub(crate) fn decode_constant_value(r: &mut BitReader<'_>, ty: &Type) -> Result<Constant, FlatError> {
    match ty {
        Type::Integer => Ok(Constant::Integer(r.read_bigint()?)),
        Type::ByteString => Ok(Constant::ByteString(r.read_bytes()?)),
        Type::String => {
            let bytes = r.read_bytes()?;
            let s = String::from_utf8(bytes)
                .map_err(|e| FlatError::new(format!("invalid UTF-8 string constant: {e}")))?;
            Ok(Constant::String(s))
        }
        Type::Unit => Ok(Constant::Unit),
        Type::Bool => Ok(Constant::Bool(r.read_bit()?)),
        Type::List(inner) => {
            let items = r.read_list_with(|reader| decode_constant_value(reader, inner))?;
            Ok(Constant::ProtoList((**inner).clone(), items))
        }
        Type::Pair(a, b) => {
            let fst = decode_constant_value(r, a)?;
            let snd = decode_constant_value(r, b)?;
            Ok(Constant::ProtoPair(
                (**a).clone(),
                (**b).clone(),
                Box::new(fst),
                Box::new(snd),
            ))
        }
        Type::Data => {
            let cbor = r.read_bytes()?;
            Ok(Constant::Data(decode_cbor_data(&cbor)?))
        }
        Type::Array(inner) => {
            let items = r.read_list_with(|reader| decode_constant_value(reader, inner))?;
            Ok(Constant::Array((**inner).clone(), items))
        }
        Type::Value => {
            let entries = r.read_list_with(|reader| {
                let cs = reader.read_bytes()?;
                let tokens = reader.read_list_with(|r2| {
                    let tn = r2.read_bytes()?;
                    let qty = r2.read_bigint()?;
                    Ok((tn, qty))
                })?;
                Ok((cs, tokens))
            })?;
            let val = PlutusValue::from_entries(entries).map_err(FlatError::new)?;
            Ok(Constant::Value(val))
        }
        Type::Bls12_381G1Element | Type::Bls12_381G2Element | Type::Bls12_381MlResult => {
            Err(FlatError::new(format!("Flat decoding is not supported for {ty}")))
        }
    }
}

pub fn encode_program(prog: &Program) -> Vec<u8> {
    let mut w = BitWriter::new();
    w.write_varuint_u64(prog.version.0 as u64);
    w.write_varuint_u64(prog.version.1 as u64);
    w.write_varuint_u64(prog.version.2 as u64);
    encode_term(&mut w, &prog.term);
    w.finish()
}

fn encode_term(w: &mut BitWriter, term: &Term) {
    // Iterative preorder walk: generated terms nest let/Apply chains
    // thousands deep, so recursion here overflows small thread stacks.
    enum Work<'a> {
        Term(&'a Term),
        Bit(bool),
    }
    let mut stack: Vec<Work<'_>> = vec![Work::Term(term)];
    while let Some(work) = stack.pop() {
        match work {
            Work::Bit(b) => w.write_bit(b),
            Work::Term(term) => match term {
                Term::Var(name) => {
                    w.write_bits(0, 4);
                    w.write_varuint_u64(name.index as u64);
                }
                Term::Delay(inner) => {
                    w.write_bits(1, 4);
                    stack.push(Work::Term(inner));
                }
                Term::Lam { body, .. } => {
                    w.write_bits(2, 4);
                    stack.push(Work::Term(body));
                }
                Term::Apply(f, a) => {
                    w.write_bits(3, 4);
                    stack.push(Work::Term(a));
                    stack.push(Work::Term(f));
                }
                Term::Constant(c) => {
                    w.write_bits(4, 4);
                    encode_constant(w, c);
                }
                Term::Force(inner) => {
                    w.write_bits(5, 4);
                    stack.push(Work::Term(inner));
                }
                Term::Error => {
                    w.write_bits(6, 4);
                }
                Term::Builtin(b) => {
                    w.write_bits(7, 4);
                    w.write_bits(b.flat_tag() as u64, 7);
                    if let Some(ext_id) = b.ext_id() {
                        w.write_varuint_u64(ext_id as u64);
                    }
                }
                Term::Constr { tag, fields } => {
                    w.write_bits(8, 4);
                    w.write_varuint_u64(*tag);
                    stack.push(Work::Bit(false));
                    for field in fields.iter().rev() {
                        stack.push(Work::Term(field));
                        stack.push(Work::Bit(true));
                    }
                }
                Term::Case {
                    scrutinee,
                    branches,
                } => {
                    w.write_bits(9, 4);
                    stack.push(Work::Bit(false));
                    for branch in branches.iter().rev() {
                        stack.push(Work::Term(branch));
                        stack.push(Work::Bit(true));
                    }
                    stack.push(Work::Term(scrutinee));
                }
            },
        }
    }
}

fn push_type_tags(ty: &Type, out: &mut Vec<u8>) {
    match ty {
        Type::Integer => out.push(0),
        Type::ByteString => out.push(1),
        Type::String => out.push(2),
        Type::Unit => out.push(3),
        Type::Bool => out.push(4),
        Type::List(inner) => {
            out.push(7);
            out.push(5);
            push_type_tags(inner, out);
        }
        Type::Array(inner) => {
            out.push(7);
            out.push(12);
            push_type_tags(inner, out);
        }
        Type::Pair(a, b) => {
            out.push(7);
            out.push(7);
            out.push(6);
            push_type_tags(a, out);
            push_type_tags(b, out);
        }
        Type::Data => out.push(8),
        Type::Bls12_381G1Element => out.push(9),
        Type::Bls12_381G2Element => out.push(10),
        Type::Bls12_381MlResult => out.push(11),
        Type::Value => out.push(13),
    }
}

fn encode_constant(w: &mut BitWriter, c: &Constant) {
    let mut tags = Vec::new();
    push_type_tags(&c.typ(), &mut tags);
    for t in tags {
        w.write_bit(true);
        w.write_bits(t as u64, 4);
    }
    w.write_bit(false);
    encode_constant_value(w, c);
}

fn encode_constant_value(w: &mut BitWriter, c: &Constant) {
    match c {
        Constant::Integer(n) => w.write_bigint(n),
        Constant::ByteString(bytes) => w.write_bytes(bytes),
        Constant::String(s) => w.write_bytes(s.as_bytes()),
        Constant::Unit => {}
        Constant::Bool(b) => w.write_bit(*b),
        Constant::ProtoList(_, items) | Constant::Array(_, items) => {
            for item in items {
                w.write_bit(true);
                encode_constant_value(w, item);
            }
            w.write_bit(false);
        }
        Constant::ProtoPair(_, _, a, b) => {
            encode_constant_value(w, a);
            encode_constant_value(w, b);
        }
        Constant::Data(d) => {
            let cbor = encode_cbor_data(d);
            w.write_bytes(&cbor);
        }
        Constant::Value(v) => {
            for (cs, inner) in &v.map {
                w.write_bit(true);
                w.write_bytes(cs);
                for (tn, &q) in inner {
                    w.write_bit(true);
                    w.write_bytes(tn);
                    w.write_bigint(&BigInt::from(q));
                }
                w.write_bit(false);
            }
            w.write_bit(false);
        }
        Constant::Bls12_381G1(_) | Constant::Bls12_381G2(_) | Constant::Bls12_381MlResult(_) => {}
    }
}

pub fn encode_cbor_data(data: &PlutusData) -> Vec<u8> {
    crate::builtins::serialise_data(data)
}

pub fn decode_cbor_data(bytes: &[u8]) -> Result<PlutusData, FlatError> {
    let mut pos = 0;
    decode_cbor_at(bytes, &mut pos)
}

fn cbor_read_head(bytes: &[u8], pos: &mut usize) -> Result<(u8, u64, u8), FlatError> {
    let b = *bytes
        .get(*pos)
        .ok_or_else(|| FlatError::new("unexpected EOF in CBOR"))?;
    *pos += 1;
    let major = b >> 5;
    let ai = b & 0x1f;
    let val = match ai {
        0..=23 => ai as u64,
        24 => {
            let v = *bytes
                .get(*pos)
                .ok_or_else(|| FlatError::new("EOF in CBOR u8"))?;
            *pos += 1;
            v as u64
        }
        25 => {
            let slice = bytes
                .get(*pos..*pos + 2)
                .ok_or_else(|| FlatError::new("EOF in CBOR u16"))?;
            *pos += 2;
            u16::from_be_bytes(slice.try_into().unwrap()) as u64
        }
        26 => {
            let slice = bytes
                .get(*pos..*pos + 4)
                .ok_or_else(|| FlatError::new("EOF in CBOR u32"))?;
            *pos += 4;
            u32::from_be_bytes(slice.try_into().unwrap()) as u64
        }
        27 => {
            let slice = bytes
                .get(*pos..*pos + 8)
                .ok_or_else(|| FlatError::new("EOF in CBOR u64"))?;
            *pos += 8;
            u64::from_be_bytes(slice.try_into().unwrap())
        }
        31 => 0,
        _ => return Err(FlatError::new("unsupported CBOR additional info")),
    };
    Ok((major, val, ai))
}

fn cbor_read_bytes_item(bytes: &[u8], pos: &mut usize) -> Result<Vec<u8>, FlatError> {
    let (major, val, ai) = cbor_read_head(bytes, pos)?;
    if major != 2 {
        return Err(FlatError::new("expected CBOR byte string"));
    }
    if ai == 31 {
        let mut out = Vec::new();
        while bytes.get(*pos) != Some(&0xff) {
            let (cm, clen, _) = cbor_read_head(bytes, pos)?;
            if cm != 2 {
                return Err(FlatError::new("expected byte chunk in indefinite bytes"));
            }
            let end = *pos + clen as usize;
            let slice = bytes
                .get(*pos..end)
                .ok_or_else(|| FlatError::new("EOF in CBOR byte chunk"))?;
            out.extend_from_slice(slice);
            *pos = end;
        }
        *pos += 1;
        Ok(out)
    } else {
        let len = val as usize;
        let slice = bytes
            .get(*pos..*pos + len)
            .ok_or_else(|| FlatError::new("EOF in CBOR bytes"))?;
        *pos += len;
        Ok(slice.to_vec())
    }
}

fn decode_cbor_at(bytes: &[u8], pos: &mut usize) -> Result<PlutusData, FlatError> {
    let (major, val, ai) = cbor_read_head(bytes, pos)?;
    match major {
        0 => Ok(PlutusData::Integer(BigInt::from(val))),
        1 => Ok(PlutusData::Integer(-BigInt::from(val) - 1)),
        2 => {
            if ai == 31 {
                let mut out = Vec::new();
                while bytes.get(*pos) != Some(&0xff) {
                    let (cm, clen, _) = cbor_read_head(bytes, pos)?;
                    if cm != 2 {
                        return Err(FlatError::new("expected byte chunk in indefinite bytes"));
                    }
                    let end = *pos + clen as usize;
                    let slice = bytes
                        .get(*pos..end)
                        .ok_or_else(|| FlatError::new("EOF in CBOR byte chunk"))?;
                    out.extend_from_slice(slice);
                    *pos = end;
                }
                *pos += 1;
                Ok(PlutusData::Bytes(out))
            } else {
                let len = val as usize;
                let slice = bytes
                    .get(*pos..*pos + len)
                    .ok_or_else(|| FlatError::new("EOF in CBOR bytes"))?;
                *pos += len;
                Ok(PlutusData::Bytes(slice.to_vec()))
            }
        }
        4 => {
            let mut items = Vec::new();
            if ai == 31 {
                while bytes.get(*pos) != Some(&0xff) {
                    items.push(decode_cbor_at(bytes, pos)?);
                }
                *pos += 1;
            } else {
                for _ in 0..val {
                    items.push(decode_cbor_at(bytes, pos)?);
                }
            }
            Ok(PlutusData::List(items))
        }
        5 => {
            let mut entries = Vec::new();
            if ai == 31 {
                while bytes.get(*pos) != Some(&0xff) {
                    let k = decode_cbor_at(bytes, pos)?;
                    let v = decode_cbor_at(bytes, pos)?;
                    entries.push((k, v));
                }
                *pos += 1;
            } else {
                for _ in 0..val {
                    let k = decode_cbor_at(bytes, pos)?;
                    let v = decode_cbor_at(bytes, pos)?;
                    entries.push((k, v));
                }
            }
            Ok(PlutusData::Map(entries))
        }
        6 => match val {
            2 => {
                let raw = cbor_read_bytes_item(bytes, pos)?;
                Ok(PlutusData::Integer(BigInt::from_bytes_be(Sign::Plus, &raw)))
            }
            3 => {
                let raw = cbor_read_bytes_item(bytes, pos)?;
                Ok(PlutusData::Integer(
                    -BigInt::from_bytes_be(Sign::Plus, &raw) - 1,
                ))
            }
            121..=127 => {
                let tag = val - 121;
                let fields = match decode_cbor_at(bytes, pos)? {
                    PlutusData::List(f) => f,
                    _ => return Err(FlatError::new("expected list in Constr")),
                };
                Ok(PlutusData::Constr(tag, fields))
            }
            1280..=1400 => {
                let tag = (val - 1280) + 7;
                let fields = match decode_cbor_at(bytes, pos)? {
                    PlutusData::List(f) => f,
                    _ => return Err(FlatError::new("expected list in Constr")),
                };
                Ok(PlutusData::Constr(tag, fields))
            }
            102 => {
                let (m, len, _) = cbor_read_head(bytes, pos)?;
                if m != 4 || len != 2 {
                    return Err(FlatError::new("expected 2-element array for tag 102"));
                }
                let (tm, tag, _) = cbor_read_head(bytes, pos)?;
                if tm != 0 {
                    return Err(FlatError::new("expected uint tag in tag 102"));
                }
                let fields = match decode_cbor_at(bytes, pos)? {
                    PlutusData::List(f) => f,
                    _ => return Err(FlatError::new("expected list in tag 102")),
                };
                Ok(PlutusData::Constr(tag, fields))
            }
            other => Err(FlatError::new(format!("unsupported CBOR tag {other}"))),
        },
        other => Err(FlatError::new(format!("unsupported CBOR major type {other}"))),
    }
}
