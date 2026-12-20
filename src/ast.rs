use num_bigint::BigInt;
use num_traits::ToPrimitive;
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Version(pub u32, pub u32, pub u32);

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub version: Version,
    pub term: Term,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Name {
    pub text: String,
    /// 1-based De Bruijn index (0 if unresolved).
    pub index: usize,
}

impl Name {
    pub fn named(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            index: 0,
        }
    }

    pub fn debruijn(index: usize) -> Self {
        Self {
            text: format!("i{index}"),
            index,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Term {
    Var(Name),
    Delay(Box<Term>),
    Lam {
        param: String,
        body: Box<Term>,
    },
    Apply(Box<Term>, Box<Term>),
    Constant(Constant),
    Force(Box<Term>),
    Error,
    Builtin(Builtin),
    Constr {
        tag: u64,
        fields: Vec<Term>,
    },
    Case {
        scrutinee: Box<Term>,
        branches: Vec<Term>,
    },
}

impl Drop for Term {
    /// Dismantle deep terms iteratively. Generated programs nest
    /// let/Apply chains thousands deep (one per frozen sequence step);
    /// the derived drop glue recurses along the chain and overflows
    /// 2 MiB test-thread stacks when such a term is dropped.
    fn drop(&mut self) {
        if matches!(
            self,
            Term::Var(_) | Term::Constant(_) | Term::Error | Term::Builtin(_)
        ) {
            return;
        }
        // `Term` implements `Drop`, so children cannot be moved out of
        // an owned term; swap each child slot for an `Error` shell and
        // queue the extracted child instead.
        fn take_children(term: &mut Term, work: &mut Vec<Term>) {
            match term {
                Term::Delay(inner) | Term::Force(inner) => {
                    work.push(*std::mem::replace(inner, Box::new(Term::Error)))
                }
                Term::Lam { body, .. } => {
                    work.push(*std::mem::replace(body, Box::new(Term::Error)))
                }
                Term::Apply(f, a) => {
                    let f = std::mem::replace(f, Box::new(Term::Error));
                    let a = std::mem::replace(a, Box::new(Term::Error));
                    work.push(*f);
                    work.push(*a);
                }
                Term::Constr { fields, .. } => work.extend(std::mem::take(fields)),
                Term::Case {
                    scrutinee,
                    branches,
                } => {
                    work.push(*std::mem::replace(scrutinee, Box::new(Term::Error)));
                    work.extend(std::mem::take(branches));
                }
                _ => {}
            }
        }
        let mut work: Vec<Term> = Vec::new();
        take_children(self, &mut work);
        while let Some(mut term) = work.pop() {
            take_children(&mut term, &mut work);
        }
    }
}

/// Alpha-equivalence check for UPLC terms (ignoring binder names and version headers).
pub fn alpha_eq_term(a: &Term, b: &Term) -> bool {
    let mut env_a = Vec::new();
    let mut env_b = Vec::new();
    alpha_eq_inner(a, b, &mut env_a, &mut env_b)
}

fn resolve_index(name: &Name, scope: &[&str]) -> Option<usize> {
    if name.index > 0 {
        Some(name.index)
    } else {
        scope
            .iter()
            .rev()
            .position(|&s| s == name.text)
            .map(|p| p + 1)
    }
}

fn alpha_eq_inner<'a>(
    a: &'a Term,
    b: &'a Term,
    env_a: &mut Vec<&'a str>,
    env_b: &mut Vec<&'a str>,
) -> bool {
    match (a, b) {
        (Term::Var(na), Term::Var(nb)) => {
            let ia = resolve_index(na, env_a);
            let ib = resolve_index(nb, env_b);
            match (ia, ib) {
                (Some(x), Some(y)) => x == y,
                (None, None) => na.text == nb.text,
                _ => false,
            }
        }
        (Term::Delay(ta), Term::Delay(tb)) | (Term::Force(ta), Term::Force(tb)) => {
            alpha_eq_inner(ta, tb, env_a, env_b)
        }
        (
            Term::Lam {
                param: pa,
                body: ba,
            },
            Term::Lam {
                param: pb,
                body: bb,
            },
        ) => {
            env_a.push(pa.as_str());
            env_b.push(pb.as_str());
            let eq = alpha_eq_inner(ba, bb, env_a, env_b);
            env_a.pop();
            env_b.pop();
            eq
        }
        (Term::Apply(fa, aa), Term::Apply(fb, ab)) => {
            alpha_eq_inner(fa, fb, env_a, env_b) && alpha_eq_inner(aa, ab, env_a, env_b)
        }
        (Term::Constant(ca), Term::Constant(cb)) => ca == cb,
        (Term::Error, Term::Error) => true,
        (Term::Builtin(ba), Term::Builtin(bb)) => ba == bb,
        (
            Term::Constr {
                tag: ta,
                fields: fa,
            },
            Term::Constr {
                tag: tb,
                fields: fb,
            },
        ) => {
            ta == tb
                && fa.len() == fb.len()
                && fa
                    .iter()
                    .zip(fb.iter())
                    .all(|(x, y)| alpha_eq_inner(x, y, env_a, env_b))
        }
        (
            Term::Case {
                scrutinee: sa,
                branches: ba,
            },
            Term::Case {
                scrutinee: sb,
                branches: bb,
            },
        ) => {
            alpha_eq_inner(sa, sb, env_a, env_b)
                && ba.len() == bb.len()
                && ba
                    .iter()
                    .zip(bb.iter())
                    .all(|(x, y)| alpha_eq_inner(x, y, env_a, env_b))
        }
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    Integer,
    ByteString,
    String,
    Unit,
    Bool,
    List(Box<Type>),
    Pair(Box<Type>, Box<Type>),
    Data,
    Bls12_381G1Element,
    Bls12_381G2Element,
    Bls12_381MlResult,
    Array(Box<Type>),
    Value,
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Integer => write!(f, "integer"),
            Type::ByteString => write!(f, "bytestring"),
            Type::String => write!(f, "string"),
            Type::Unit => write!(f, "unit"),
            Type::Bool => write!(f, "bool"),
            Type::List(inner) => write!(f, "(list {inner})"),
            Type::Pair(a, b) => write!(f, "(pair {a} {b})"),
            Type::Data => write!(f, "data"),
            Type::Bls12_381G1Element => write!(f, "bls12_381_G1_element"),
            Type::Bls12_381G2Element => write!(f, "bls12_381_G2_element"),
            Type::Bls12_381MlResult => write!(f, "bls12_381_mlresult"),
            Type::Array(inner) => write!(f, "(array {inner})"),
            Type::Value => write!(f, "value"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PlutusData {
    Constr(u64, Vec<PlutusData>),
    Map(Vec<(PlutusData, PlutusData)>),
    List(Vec<PlutusData>),
    Integer(BigInt),
    Bytes(Vec<u8>),
}

impl fmt::Display for PlutusData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlutusData::Constr(tag, fields) => {
                write!(f, "(Constr {tag} [")?;
                for (i, field) in fields.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{field}")?;
                }
                write!(f, "])")
            }
            PlutusData::Map(entries) => {
                write!(f, "(Map [")?;
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "({k}, {v})")?;
                }
                write!(f, "])")
            }
            PlutusData::List(items) => {
                write!(f, "(List [")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{item}")?;
                }
                write!(f, "])")
            }
            PlutusData::Integer(n) => write!(f, "(I {n})"),
            PlutusData::Bytes(bytes) => {
                write!(f, "(B #")?;
                for b in bytes {
                    write!(f, "{b:02x}")?;
                }
                write!(f, ")")
            }
        }
    }
}

#[cfg(feature = "bls")]
#[derive(Clone, Copy)]
pub struct BlsG1(pub blst::blst_p1);

#[cfg(feature = "bls")]
impl BlsG1 {
    pub fn zero() -> Self {
        Self(blst::blst_p1::default())
    }

    pub fn compress(&self) -> [u8; 48] {
        let mut out = [0u8; 48];
        unsafe { blst::blst_p1_compress(out.as_mut_ptr(), &self.0) };
        out
    }

    pub fn from_compressed(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() != 48 {
            return Err(format!(
                "invalid G1 compressed length: {} (expected 48)",
                bytes.len()
            ));
        }
        if (bytes[0] & 0x80) == 0 {
            return Err("G1 point is not in compressed form".into());
        }
        let mut aff = blst::blst_p1_affine::default();
        let err = unsafe { blst::blst_p1_uncompress(&mut aff, bytes.as_ptr()) };
        if err != blst::BLST_ERROR::BLST_SUCCESS {
            return Err(format!("G1 uncompress failed: {err:?}"));
        }
        let mut p1 = blst::blst_p1::default();
        unsafe { blst::blst_p1_from_affine(&mut p1, &aff) };
        if !unsafe { blst::blst_p1_in_g1(&p1) } {
            return Err("G1 point is not in G1 subgroup".into());
        }
        Ok(Self(p1))
    }
}

#[cfg(feature = "bls")]
impl PartialEq for BlsG1 {
    fn eq(&self, other: &Self) -> bool {
        unsafe { blst::blst_p1_is_equal(&self.0, &other.0) }
    }
}
#[cfg(feature = "bls")]
impl Eq for BlsG1 {}

#[cfg(not(feature = "bls"))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct BlsG1(pub [u8; 48]);

#[cfg(not(feature = "bls"))]
impl BlsG1 {
    pub fn zero() -> Self {
        Self([0u8; 48])
    }
    pub fn compress(&self) -> [u8; 48] {
        self.0
    }
    pub fn from_compressed(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() != 48 {
            return Err(format!(
                "invalid G1 compressed length: {} (expected 48)",
                bytes.len()
            ));
        }
        let mut out = [0u8; 48];
        out.copy_from_slice(bytes);
        Ok(Self(out))
    }
}

impl fmt::Debug for BlsG1 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BlsG1({self})")
    }
}

impl fmt::Display for BlsG1 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x")?;
        for b in self.compress() {
            write!(f, "{b:02x}")?;
        }
        Ok(())
    }
}

#[cfg(feature = "bls")]
#[derive(Clone, Copy)]
pub struct BlsG2(pub blst::blst_p2);

#[cfg(feature = "bls")]
impl BlsG2 {
    pub fn zero() -> Self {
        Self(blst::blst_p2::default())
    }

    pub fn compress(&self) -> [u8; 96] {
        let mut out = [0u8; 96];
        unsafe { blst::blst_p2_compress(out.as_mut_ptr(), &self.0) };
        out
    }

    pub fn from_compressed(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() != 96 {
            return Err(format!(
                "invalid G2 compressed length: {} (expected 96)",
                bytes.len()
            ));
        }
        if (bytes[0] & 0x80) == 0 {
            return Err("G2 point is not in compressed form".into());
        }
        let mut aff = blst::blst_p2_affine::default();
        let err = unsafe { blst::blst_p2_uncompress(&mut aff, bytes.as_ptr()) };
        if err != blst::BLST_ERROR::BLST_SUCCESS {
            return Err(format!("G2 uncompress failed: {err:?}"));
        }
        let mut p2 = blst::blst_p2::default();
        unsafe { blst::blst_p2_from_affine(&mut p2, &aff) };
        if !unsafe { blst::blst_p2_in_g2(&p2) } {
            return Err("G2 point is not in G2 subgroup".into());
        }
        Ok(Self(p2))
    }
}

#[cfg(feature = "bls")]
impl PartialEq for BlsG2 {
    fn eq(&self, other: &Self) -> bool {
        unsafe { blst::blst_p2_is_equal(&self.0, &other.0) }
    }
}
#[cfg(feature = "bls")]
impl Eq for BlsG2 {}

#[cfg(not(feature = "bls"))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct BlsG2(pub [u8; 96]);

#[cfg(not(feature = "bls"))]
impl BlsG2 {
    pub fn zero() -> Self {
        Self([0u8; 96])
    }
    pub fn compress(&self) -> [u8; 96] {
        self.0
    }
    pub fn from_compressed(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() != 96 {
            return Err(format!(
                "invalid G2 compressed length: {} (expected 96)",
                bytes.len()
            ));
        }
        let mut out = [0u8; 96];
        out.copy_from_slice(bytes);
        Ok(Self(out))
    }
}

impl fmt::Debug for BlsG2 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BlsG2({self})")
    }
}

impl fmt::Display for BlsG2 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x")?;
        for b in self.compress() {
            write!(f, "{b:02x}")?;
        }
        Ok(())
    }
}

#[cfg(feature = "bls")]
#[derive(Clone)]
pub struct BlsMlResult(pub Box<blst::blst_fp12>);

#[cfg(feature = "bls")]
impl PartialEq for BlsMlResult {
    fn eq(&self, other: &Self) -> bool {
        unsafe { blst::blst_fp12_is_equal(&*self.0, &*other.0) }
    }
}
#[cfg(feature = "bls")]
impl Eq for BlsMlResult {}

#[cfg(not(feature = "bls"))]
#[derive(Clone, PartialEq, Eq)]
pub struct BlsMlResult(pub Box<[u8; 96]>);

impl fmt::Debug for BlsMlResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<opaque>")
    }
}

impl fmt::Display for BlsMlResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<opaque>")
    }
}

/// CIP-153 canonical Plutus Value: normalized nested map from `(currency, token)` to signed 128-bit integer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlutusValue {
    pub map: BTreeMap<Vec<u8>, BTreeMap<Vec<u8>, i128>>,
}

impl PlutusValue {
    pub const MAX_KEY_LEN: usize = 32;

    pub fn empty() -> Self {
        Self {
            map: BTreeMap::new(),
        }
    }

    pub fn total_size(&self) -> usize {
        self.map.values().map(|inner| inner.len()).sum()
    }

    pub fn has_negative(&self) -> bool {
        self.map
            .values()
            .any(|inner| inner.values().any(|&q| q < 0))
    }

    pub fn from_entries(
        entries: Vec<(Vec<u8>, Vec<(Vec<u8>, BigInt)>)>,
    ) -> Result<Self, String> {
        let mut map: BTreeMap<Vec<u8>, BTreeMap<Vec<u8>, i128>> = BTreeMap::new();
        for (cs, tokens) in entries {
            if cs.len() > Self::MAX_KEY_LEN {
                return Err(format!("Value currency symbol exceeds 32 bytes: {}", cs.len()));
            }
            let inner = map.entry(cs).or_default();
            for (tn, qty) in tokens {
                if tn.len() > Self::MAX_KEY_LEN {
                    return Err(format!("Value token name exceeds 32 bytes: {}", tn.len()));
                }
                let q = qty
                    .to_i128()
                    .ok_or_else(|| format!("Value quantity out of i128 bounds: {qty}"))?;
                let cur = inner.get(&tn).copied().unwrap_or(0);
                // Note: checked_add matches Value.fromList behavior in PlutusCore.Value
                // while rejecting intermediate i128 overflow only if caller passes huge summed literals.
                let sum = cur
                    .checked_add(q)
                    .ok_or_else(|| "Value quantity overflow when combining duplicates".to_string())?;
                inner.insert(tn, sum);
            }
        }
        // Validate quantities and normalize away zeros / empty maps.
        map.retain(|_, inner| {
            inner.retain(|_, q| *q != 0);
            !inner.is_empty()
        });
        Ok(Self { map })
    }
}

impl fmt::Display for PlutusValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[")?;
        for (i, (cs, tokens)) in self.map.iter().enumerate() {
            if i > 0 {
                write!(f, ", ")?;
            }
            write!(f, "(#")?;
            for b in cs {
                write!(f, "{b:02x}")?;
            }
            write!(f, ", [")?;
            for (j, (tn, q)) in tokens.iter().enumerate() {
                if j > 0 {
                    write!(f, ", ")?;
                }
                write!(f, "(#")?;
                for b in tn {
                    write!(f, "{b:02x}")?;
                }
                write!(f, ", {q})")?;
            }
            write!(f, "])")?;
        }
        write!(f, "]")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Constant {
    Integer(BigInt),
    ByteString(Vec<u8>),
    String(String),
    Unit,
    Bool(bool),
    ProtoList(Type, Vec<Constant>),
    ProtoPair(Type, Type, Box<Constant>, Box<Constant>),
    Data(PlutusData),
    Bls12_381G1(BlsG1),
    Bls12_381G2(BlsG2),
    Bls12_381MlResult(BlsMlResult),
    Array(Type, Vec<Constant>),
    Value(PlutusValue),
}

impl Constant {
    pub fn typ(&self) -> Type {
        match self {
            Constant::Integer(_) => Type::Integer,
            Constant::ByteString(_) => Type::ByteString,
            Constant::String(_) => Type::String,
            Constant::Unit => Type::Unit,
            Constant::Bool(_) => Type::Bool,
            Constant::ProtoList(ty, _) => Type::List(Box::new(ty.clone())),
            Constant::ProtoPair(a, b, _, _) => Type::Pair(Box::new(a.clone()), Box::new(b.clone())),
            Constant::Data(_) => Type::Data,
            Constant::Bls12_381G1(_) => Type::Bls12_381G1Element,
            Constant::Bls12_381G2(_) => Type::Bls12_381G2Element,
            Constant::Bls12_381MlResult(_) => Type::Bls12_381MlResult,
            Constant::Array(ty, _) => Type::Array(Box::new(ty.clone())),
            Constant::Value(_) => Type::Value,
        }
    }
}

impl fmt::Display for Constant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Constant::Integer(n) => write!(f, "{n}"),
            Constant::ByteString(bytes) => {
                write!(f, "#")?;
                for b in bytes {
                    write!(f, "{b:02x}")?;
                }
                Ok(())
            }
            Constant::String(s) => write!(f, "{s:?}"),
            Constant::Unit => write!(f, "()"),
            Constant::Bool(true) => write!(f, "True"),
            Constant::Bool(false) => write!(f, "False"),
            Constant::ProtoList(_, items) | Constant::Array(_, items) => {
                write!(f, "[")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{item}")?;
                }
                write!(f, "]")
            }
            Constant::ProtoPair(_, _, a, b) => write!(f, "({a}, {b})"),
            Constant::Data(d) => write!(f, "{d}"),
            Constant::Bls12_381G1(g) => write!(f, "{g}"),
            Constant::Bls12_381G2(g) => write!(f, "{g}"),
            Constant::Bls12_381MlResult(m) => write!(f, "{m}"),
            Constant::Value(v) => write!(f, "{v}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(non_camel_case_types)]
#[repr(u16)]
pub enum Builtin {
    AddInteger = 0,
    SubtractInteger = 1,
    MultiplyInteger = 2,
    DivideInteger = 3,
    QuotientInteger = 4,
    RemainderInteger = 5,
    ModInteger = 6,
    EqualsInteger = 7,
    LessThanInteger = 8,
    LessThanEqualsInteger = 9,
    AppendByteString = 10,
    ConsByteString = 11,
    SliceByteString = 12,
    LengthOfByteString = 13,
    IndexByteString = 14,
    EqualsByteString = 15,
    LessThanByteString = 16,
    LessThanEqualsByteString = 17,
    Sha2_256 = 18,
    Sha3_256 = 19,
    Blake2b_256 = 20,
    VerifyEd25519Signature = 21,
    AppendString = 22,
    EqualsString = 23,
    EncodeUtf8 = 24,
    DecodeUtf8 = 25,
    IfThenElse = 26,
    ChooseUnit = 27,
    Trace = 28,
    FstPair = 29,
    SndPair = 30,
    ChooseList = 31,
    MkCons = 32,
    HeadList = 33,
    TailList = 34,
    NullList = 35,
    ChooseData = 36,
    ConstrData = 37,
    MapData = 38,
    ListData = 39,
    IData = 40,
    BData = 41,
    UnConstrData = 42,
    UnMapData = 43,
    UnListData = 44,
    UnIData = 45,
    UnBData = 46,
    EqualsData = 47,
    MkPairData = 48,
    MkNilData = 49,
    MkNilPairData = 50,
    SerialiseData = 51,
    VerifyEcdsaSecp256k1Signature = 52,
    VerifySchnorrSecp256k1Signature = 53,
    Bls12_381_G1_add = 54,
    Bls12_381_G1_neg = 55,
    Bls12_381_G1_scalarMul = 56,
    Bls12_381_G1_equal = 57,
    Bls12_381_G1_compress = 58,
    Bls12_381_G1_uncompress = 59,
    Bls12_381_G1_hashToGroup = 60,
    Bls12_381_G2_add = 61,
    Bls12_381_G2_neg = 62,
    Bls12_381_G2_scalarMul = 63,
    Bls12_381_G2_equal = 64,
    Bls12_381_G2_compress = 65,
    Bls12_381_G2_uncompress = 66,
    Bls12_381_G2_hashToGroup = 67,
    Bls12_381_millerLoop = 68,
    Bls12_381_mulMlResult = 69,
    Bls12_381_finalVerify = 70,
    Keccak_256 = 71,
    Blake2b_224 = 72,
    IntegerToByteString = 73,
    ByteStringToInteger = 74,
    AndByteString = 75,
    OrByteString = 76,
    XorByteString = 77,
    ComplementByteString = 78,
    ReadBit = 79,
    WriteBits = 80,
    ReplicateByte = 81,
    ShiftByteString = 82,
    RotateByteString = 83,
    CountSetBits = 84,
    FindFirstSetBit = 85,
    Ripemd_160 = 86,
    ExpModInteger = 87,
    DropList = 88,
    LengthOfArray = 89,
    ListToArray = 90,
    IndexArray = 91,
    Bls12_381_G1_multiScalarMul = 92,
    Bls12_381_G2_multiScalarMul = 93,
    InsertCoin = 94,
    LookupCoin = 95,
    UnionValue = 96,
    ValueContains = 97,
    ValueData = 98,
    UnValueData = 99,
    ScaleValue = 100,
    FfiOpen = 101,
    FfiSym = 102,
    FfiCall = 103,
    FfiAlloc = 104,
    FfiFree = 105,
    FfiRead = 106,
    FfiWrite = 107,
    FfiLoad32 = 108,
    FfiStore32 = 109,
    FfiLoadI8 = 110,
    FfiStore8 = 111,
    FfiLoadU8 = 112,
    FfiLoad16 = 113,
    FfiStore16 = 114,
    FfiLoad64 = 115,
    FfiStore64 = 116,
    F32Add = 117,
    F32Sub = 118,
    F32Mul = 119,
    F32Div = 120,
    F32Lt = 121,
    F64Add = 122,
    F64Sub = 123,
    F64Mul = 124,
    F64Div = 125,
    F64Lt = 126,
    // `uplcrane-v2` extended builtins: Flat escape tag 127 + LEB128 `ext_id`.
    // Discriminants are `127 + ext_id` (0..=30), contiguous after 126.
    MemLoadI8 = 127,
    MemLoadU8 = 128,
    MemLoadI16 = 129,
    MemLoadU16 = 130,
    MemLoadI32 = 131,
    MemLoadU32 = 132,
    MemLoadI64 = 133,
    MemStore8 = 134,
    MemStore16 = 135,
    MemStore32 = 136,
    MemStore64 = 137,
    MemCopy = 138,
    MemMove = 139,
    MemSet = 140,
    MemCmp = 141,
    MemInit = 142,
    I32Add = 143,
    I32Sub = 144,
    I32Mul = 145,
    I32DivS = 146,
    I32DivU = 147,
    I32RemS = 148,
    I32RemU = 149,
    I32And = 150,
    I32Or = 151,
    I32Xor = 152,
    I32Shl = 153,
    I32ShrU = 154,
    I32Sar = 155,
    FixedMul16 = 156,
    FixedDiv16 = 157,
}

impl Builtin {
    pub const fn force_count(self) -> u8 {
        match self {
            Builtin::IfThenElse
            | Builtin::ChooseUnit
            | Builtin::Trace
            | Builtin::MkCons
            | Builtin::HeadList
            | Builtin::TailList
            | Builtin::NullList
            | Builtin::ChooseData
            | Builtin::DropList
            | Builtin::LengthOfArray
            | Builtin::ListToArray
            | Builtin::IndexArray => 1,
            Builtin::FstPair | Builtin::SndPair | Builtin::ChooseList => 2,
            _ => 0,
        }
    }

    pub const fn arity(self) -> u8 {
        match self {
            Builtin::LengthOfByteString
            | Builtin::Sha2_256
            | Builtin::Sha3_256
            | Builtin::Blake2b_256
            | Builtin::EncodeUtf8
            | Builtin::DecodeUtf8
            | Builtin::FstPair
            | Builtin::SndPair
            | Builtin::HeadList
            | Builtin::TailList
            | Builtin::NullList
            | Builtin::MapData
            | Builtin::ListData
            | Builtin::IData
            | Builtin::BData
            | Builtin::UnConstrData
            | Builtin::UnMapData
            | Builtin::UnListData
            | Builtin::UnIData
            | Builtin::UnBData
            | Builtin::MkNilData
            | Builtin::MkNilPairData
            | Builtin::SerialiseData
            | Builtin::Bls12_381_G1_neg
            | Builtin::Bls12_381_G1_compress
            | Builtin::Bls12_381_G1_uncompress
            | Builtin::Bls12_381_G2_neg
            | Builtin::Bls12_381_G2_compress
            | Builtin::Bls12_381_G2_uncompress
            | Builtin::Keccak_256
            | Builtin::Blake2b_224
            | Builtin::ComplementByteString
            | Builtin::CountSetBits
            | Builtin::FindFirstSetBit
            | Builtin::Ripemd_160
            | Builtin::LengthOfArray
            | Builtin::ListToArray
            | Builtin::ValueData
            | Builtin::UnValueData
            | Builtin::FfiOpen
            | Builtin::FfiAlloc
            | Builtin::FfiFree
            | Builtin::MemLoadI8
            | Builtin::MemLoadU8
            | Builtin::MemLoadI16
            | Builtin::MemLoadU16
            | Builtin::MemLoadI32
            | Builtin::MemLoadU32
            | Builtin::MemLoadI64 => 1,

            Builtin::AddInteger
            | Builtin::SubtractInteger
            | Builtin::MultiplyInteger
            | Builtin::DivideInteger
            | Builtin::QuotientInteger
            | Builtin::RemainderInteger
            | Builtin::ModInteger
            | Builtin::EqualsInteger
            | Builtin::LessThanInteger
            | Builtin::LessThanEqualsInteger
            | Builtin::AppendByteString
            | Builtin::ConsByteString
            | Builtin::IndexByteString
            | Builtin::EqualsByteString
            | Builtin::LessThanByteString
            | Builtin::LessThanEqualsByteString
            | Builtin::AppendString
            | Builtin::EqualsString
            | Builtin::ChooseUnit
            | Builtin::Trace
            | Builtin::MkCons
            | Builtin::ConstrData
            | Builtin::EqualsData
            | Builtin::MkPairData
            | Builtin::Bls12_381_G1_add
            | Builtin::Bls12_381_G1_scalarMul
            | Builtin::Bls12_381_G1_equal
            | Builtin::Bls12_381_G1_hashToGroup
            | Builtin::Bls12_381_G2_add
            | Builtin::Bls12_381_G2_scalarMul
            | Builtin::Bls12_381_G2_equal
            | Builtin::Bls12_381_G2_hashToGroup
            | Builtin::Bls12_381_millerLoop
            | Builtin::Bls12_381_mulMlResult
            | Builtin::Bls12_381_finalVerify
            | Builtin::ByteStringToInteger
            | Builtin::ReadBit
            | Builtin::ReplicateByte
            | Builtin::ShiftByteString
            | Builtin::RotateByteString
            | Builtin::DropList
            | Builtin::IndexArray
            | Builtin::Bls12_381_G1_multiScalarMul
            | Builtin::Bls12_381_G2_multiScalarMul
            | Builtin::UnionValue
            | Builtin::ValueContains
            | Builtin::ScaleValue
            | Builtin::FfiSym
            | Builtin::FfiRead
            | Builtin::FfiWrite
            | Builtin::FfiLoad32
            | Builtin::FfiLoadI8
            | Builtin::FfiLoadU8
            | Builtin::FfiLoad16
            | Builtin::FfiLoad64
            | Builtin::F32Add
            | Builtin::F32Sub
            | Builtin::F32Mul
            | Builtin::F32Div
            | Builtin::F32Lt
            | Builtin::F64Add
            | Builtin::F64Sub
            | Builtin::F64Mul
            | Builtin::F64Div
            | Builtin::F64Lt
            | Builtin::MemStore8
            | Builtin::MemStore16
            | Builtin::MemStore32
            | Builtin::MemStore64
            | Builtin::MemInit
            | Builtin::I32Add
            | Builtin::I32Sub
            | Builtin::I32Mul
            | Builtin::I32DivS
            | Builtin::I32DivU
            | Builtin::I32RemS
            | Builtin::I32RemU
            | Builtin::I32And
            | Builtin::I32Or
            | Builtin::I32Xor
            | Builtin::I32Shl
            | Builtin::I32ShrU
            | Builtin::I32Sar
            | Builtin::FixedMul16
            | Builtin::FixedDiv16 => 2,

            Builtin::SliceByteString
            | Builtin::VerifyEd25519Signature
            | Builtin::IfThenElse
            | Builtin::ChooseList
            | Builtin::VerifyEcdsaSecp256k1Signature
            | Builtin::VerifySchnorrSecp256k1Signature
            | Builtin::IntegerToByteString
            | Builtin::AndByteString
            | Builtin::OrByteString
            | Builtin::XorByteString
            | Builtin::WriteBits
            | Builtin::ExpModInteger
            | Builtin::LookupCoin
            | Builtin::FfiCall
            | Builtin::FfiStore32
            | Builtin::FfiStore8
            | Builtin::FfiStore16
            | Builtin::FfiStore64
            | Builtin::MemCopy
            | Builtin::MemMove
            | Builtin::MemSet
            | Builtin::MemCmp => 3,

            Builtin::InsertCoin => 4,

            Builtin::ChooseData => 6,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Builtin::AddInteger => "addInteger",
            Builtin::SubtractInteger => "subtractInteger",
            Builtin::MultiplyInteger => "multiplyInteger",
            Builtin::DivideInteger => "divideInteger",
            Builtin::QuotientInteger => "quotientInteger",
            Builtin::RemainderInteger => "remainderInteger",
            Builtin::ModInteger => "modInteger",
            Builtin::EqualsInteger => "equalsInteger",
            Builtin::LessThanInteger => "lessThanInteger",
            Builtin::LessThanEqualsInteger => "lessThanEqualsInteger",
            Builtin::AppendByteString => "appendByteString",
            Builtin::ConsByteString => "consByteString",
            Builtin::SliceByteString => "sliceByteString",
            Builtin::LengthOfByteString => "lengthOfByteString",
            Builtin::IndexByteString => "indexByteString",
            Builtin::EqualsByteString => "equalsByteString",
            Builtin::LessThanByteString => "lessThanByteString",
            Builtin::LessThanEqualsByteString => "lessThanEqualsByteString",
            Builtin::Sha2_256 => "sha2_256",
            Builtin::Sha3_256 => "sha3_256",
            Builtin::Blake2b_256 => "blake2b_256",
            Builtin::VerifyEd25519Signature => "verifyEd25519Signature",
            Builtin::AppendString => "appendString",
            Builtin::EqualsString => "equalsString",
            Builtin::EncodeUtf8 => "encodeUtf8",
            Builtin::DecodeUtf8 => "decodeUtf8",
            Builtin::IfThenElse => "ifThenElse",
            Builtin::ChooseUnit => "chooseUnit",
            Builtin::Trace => "trace",
            Builtin::FstPair => "fstPair",
            Builtin::SndPair => "sndPair",
            Builtin::ChooseList => "chooseList",
            Builtin::MkCons => "mkCons",
            Builtin::HeadList => "headList",
            Builtin::TailList => "tailList",
            Builtin::NullList => "nullList",
            Builtin::ChooseData => "chooseData",
            Builtin::ConstrData => "constrData",
            Builtin::MapData => "mapData",
            Builtin::ListData => "listData",
            Builtin::IData => "iData",
            Builtin::BData => "bData",
            Builtin::UnConstrData => "unConstrData",
            Builtin::UnMapData => "unMapData",
            Builtin::UnListData => "unListData",
            Builtin::UnIData => "unIData",
            Builtin::UnBData => "unBData",
            Builtin::EqualsData => "equalsData",
            Builtin::MkPairData => "mkPairData",
            Builtin::MkNilData => "mkNilData",
            Builtin::MkNilPairData => "mkNilPairData",
            Builtin::SerialiseData => "serialiseData",
            Builtin::VerifyEcdsaSecp256k1Signature => "verifyEcdsaSecp256k1Signature",
            Builtin::VerifySchnorrSecp256k1Signature => "verifySchnorrSecp256k1Signature",
            Builtin::Bls12_381_G1_add => "bls12_381_G1_add",
            Builtin::Bls12_381_G1_neg => "bls12_381_G1_neg",
            Builtin::Bls12_381_G1_scalarMul => "bls12_381_G1_scalarMul",
            Builtin::Bls12_381_G1_equal => "bls12_381_G1_equal",
            Builtin::Bls12_381_G1_compress => "bls12_381_G1_compress",
            Builtin::Bls12_381_G1_uncompress => "bls12_381_G1_uncompress",
            Builtin::Bls12_381_G1_hashToGroup => "bls12_381_G1_hashToGroup",
            Builtin::Bls12_381_G2_add => "bls12_381_G2_add",
            Builtin::Bls12_381_G2_neg => "bls12_381_G2_neg",
            Builtin::Bls12_381_G2_scalarMul => "bls12_381_G2_scalarMul",
            Builtin::Bls12_381_G2_equal => "bls12_381_G2_equal",
            Builtin::Bls12_381_G2_compress => "bls12_381_G2_compress",
            Builtin::Bls12_381_G2_uncompress => "bls12_381_G2_uncompress",
            Builtin::Bls12_381_G2_hashToGroup => "bls12_381_G2_hashToGroup",
            Builtin::Bls12_381_millerLoop => "bls12_381_millerLoop",
            Builtin::Bls12_381_mulMlResult => "bls12_381_mulMlResult",
            Builtin::Bls12_381_finalVerify => "bls12_381_finalVerify",
            Builtin::Keccak_256 => "keccak_256",
            Builtin::Blake2b_224 => "blake2b_224",
            Builtin::IntegerToByteString => "integerToByteString",
            Builtin::ByteStringToInteger => "byteStringToInteger",
            Builtin::AndByteString => "andByteString",
            Builtin::OrByteString => "orByteString",
            Builtin::XorByteString => "xorByteString",
            Builtin::ComplementByteString => "complementByteString",
            Builtin::ReadBit => "readBit",
            Builtin::WriteBits => "writeBits",
            Builtin::ReplicateByte => "replicateByte",
            Builtin::ShiftByteString => "shiftByteString",
            Builtin::RotateByteString => "rotateByteString",
            Builtin::CountSetBits => "countSetBits",
            Builtin::FindFirstSetBit => "findFirstSetBit",
            Builtin::Ripemd_160 => "ripemd_160",
            Builtin::ExpModInteger => "expModInteger",
            Builtin::DropList => "dropList",
            Builtin::LengthOfArray => "lengthOfArray",
            Builtin::ListToArray => "listToArray",
            Builtin::IndexArray => "indexArray",
            Builtin::Bls12_381_G1_multiScalarMul => "bls12_381_G1_multiScalarMul",
            Builtin::Bls12_381_G2_multiScalarMul => "bls12_381_G2_multiScalarMul",
            Builtin::InsertCoin => "insertCoin",
            Builtin::LookupCoin => "lookupCoin",
            Builtin::UnionValue => "unionValue",
            Builtin::ValueContains => "valueContains",
            Builtin::ValueData => "valueData",
            Builtin::UnValueData => "unValueData",
            Builtin::ScaleValue => "scaleValue",
            Builtin::FfiOpen => "ffiOpen",
            Builtin::FfiSym => "ffiSym",
            Builtin::FfiCall => "ffiCall",
            Builtin::FfiAlloc => "ffiAlloc",
            Builtin::FfiFree => "ffiFree",
            Builtin::FfiRead => "ffiRead",
            Builtin::FfiWrite => "ffiWrite",
            Builtin::FfiLoad32 => "ffiLoad32",
            Builtin::FfiStore32 => "ffiStore32",
            Builtin::FfiLoadI8 => "ffiLoadI8",
            Builtin::FfiStore8 => "ffiStore8",
            Builtin::FfiLoadU8 => "ffiLoadU8",
            Builtin::FfiLoad16 => "ffiLoad16",
            Builtin::FfiStore16 => "ffiStore16",
            Builtin::FfiLoad64 => "ffiLoad64",
            Builtin::FfiStore64 => "ffiStore64",
            Builtin::F32Add => "f32Add",
            Builtin::F32Sub => "f32Sub",
            Builtin::F32Mul => "f32Mul",
            Builtin::F32Div => "f32Div",
            Builtin::F32Lt => "f32Lt",
            Builtin::F64Add => "f64Add",
            Builtin::F64Sub => "f64Sub",
            Builtin::F64Mul => "f64Mul",
            Builtin::F64Div => "f64Div",
            Builtin::F64Lt => "f64Lt",
            Builtin::MemLoadI8 => "memLoadI8",
            Builtin::MemLoadU8 => "memLoadU8",
            Builtin::MemLoadI16 => "memLoadI16",
            Builtin::MemLoadU16 => "memLoadU16",
            Builtin::MemLoadI32 => "memLoadI32",
            Builtin::MemLoadU32 => "memLoadU32",
            Builtin::MemLoadI64 => "memLoadI64",
            Builtin::MemStore8 => "memStore8",
            Builtin::MemStore16 => "memStore16",
            Builtin::MemStore32 => "memStore32",
            Builtin::MemStore64 => "memStore64",
            Builtin::MemCopy => "memCopy",
            Builtin::MemMove => "memMove",
            Builtin::MemSet => "memSet",
            Builtin::MemCmp => "memCmp",
            Builtin::MemInit => "memInit",
            Builtin::I32Add => "i32Add",
            Builtin::I32Sub => "i32Sub",
            Builtin::I32Mul => "i32Mul",
            Builtin::I32DivS => "i32DivS",
            Builtin::I32DivU => "i32DivU",
            Builtin::I32RemS => "i32RemS",
            Builtin::I32RemU => "i32RemU",
            Builtin::I32And => "i32And",
            Builtin::I32Or => "i32Or",
            Builtin::I32Xor => "i32Xor",
            Builtin::I32Shl => "i32Shl",
            Builtin::I32ShrU => "i32ShrU",
            Builtin::I32Sar => "i32Sar",
            Builtin::FixedMul16 => "fixedMul16",
            Builtin::FixedDiv16 => "fixedDiv16",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "addInteger" => Builtin::AddInteger,
            "subtractInteger" => Builtin::SubtractInteger,
            "multiplyInteger" => Builtin::MultiplyInteger,
            "divideInteger" => Builtin::DivideInteger,
            "quotientInteger" => Builtin::QuotientInteger,
            "remainderInteger" => Builtin::RemainderInteger,
            "modInteger" => Builtin::ModInteger,
            "equalsInteger" => Builtin::EqualsInteger,
            "lessThanInteger" => Builtin::LessThanInteger,
            "lessThanEqualsInteger" => Builtin::LessThanEqualsInteger,
            "appendByteString" => Builtin::AppendByteString,
            "consByteString" => Builtin::ConsByteString,
            "sliceByteString" => Builtin::SliceByteString,
            "lengthOfByteString" => Builtin::LengthOfByteString,
            "indexByteString" => Builtin::IndexByteString,
            "equalsByteString" => Builtin::EqualsByteString,
            "lessThanByteString" => Builtin::LessThanByteString,
            "lessThanEqualsByteString" => Builtin::LessThanEqualsByteString,
            "sha2_256" => Builtin::Sha2_256,
            "sha3_256" => Builtin::Sha3_256,
            "blake2b_256" => Builtin::Blake2b_256,
            "verifyEd25519Signature" => Builtin::VerifyEd25519Signature,
            "appendString" => Builtin::AppendString,
            "equalsString" => Builtin::EqualsString,
            "encodeUtf8" => Builtin::EncodeUtf8,
            "decodeUtf8" => Builtin::DecodeUtf8,
            "ifThenElse" => Builtin::IfThenElse,
            "chooseUnit" => Builtin::ChooseUnit,
            "trace" => Builtin::Trace,
            "fstPair" => Builtin::FstPair,
            "sndPair" => Builtin::SndPair,
            "chooseList" => Builtin::ChooseList,
            "mkCons" => Builtin::MkCons,
            "headList" => Builtin::HeadList,
            "tailList" => Builtin::TailList,
            "nullList" => Builtin::NullList,
            "chooseData" => Builtin::ChooseData,
            "constrData" => Builtin::ConstrData,
            "mapData" => Builtin::MapData,
            "listData" => Builtin::ListData,
            "iData" => Builtin::IData,
            "bData" => Builtin::BData,
            "unConstrData" => Builtin::UnConstrData,
            "unMapData" => Builtin::UnMapData,
            "unListData" => Builtin::UnListData,
            "unIData" => Builtin::UnIData,
            "unBData" => Builtin::UnBData,
            "equalsData" => Builtin::EqualsData,
            "mkPairData" => Builtin::MkPairData,
            "mkNilData" => Builtin::MkNilData,
            "mkNilPairData" => Builtin::MkNilPairData,
            "serialiseData" => Builtin::SerialiseData,
            "verifyEcdsaSecp256k1Signature" => Builtin::VerifyEcdsaSecp256k1Signature,
            "verifySchnorrSecp256k1Signature" => Builtin::VerifySchnorrSecp256k1Signature,
            "bls12_381_G1_add" => Builtin::Bls12_381_G1_add,
            "bls12_381_G1_neg" => Builtin::Bls12_381_G1_neg,
            "bls12_381_G1_scalarMul" => Builtin::Bls12_381_G1_scalarMul,
            "bls12_381_G1_equal" => Builtin::Bls12_381_G1_equal,
            "bls12_381_G1_compress" => Builtin::Bls12_381_G1_compress,
            "bls12_381_G1_uncompress" => Builtin::Bls12_381_G1_uncompress,
            "bls12_381_G1_hashToGroup" => Builtin::Bls12_381_G1_hashToGroup,
            "bls12_381_G2_add" => Builtin::Bls12_381_G2_add,
            "bls12_381_G2_neg" => Builtin::Bls12_381_G2_neg,
            "bls12_381_G2_scalarMul" => Builtin::Bls12_381_G2_scalarMul,
            "bls12_381_G2_equal" => Builtin::Bls12_381_G2_equal,
            "bls12_381_G2_compress" => Builtin::Bls12_381_G2_compress,
            "bls12_381_G2_uncompress" => Builtin::Bls12_381_G2_uncompress,
            "bls12_381_G2_hashToGroup" => Builtin::Bls12_381_G2_hashToGroup,
            "bls12_381_millerLoop" => Builtin::Bls12_381_millerLoop,
            "bls12_381_mulMlResult" => Builtin::Bls12_381_mulMlResult,
            "bls12_381_finalVerify" => Builtin::Bls12_381_finalVerify,
            "keccak_256" => Builtin::Keccak_256,
            "blake2b_224" => Builtin::Blake2b_224,
            "integerToByteString" => Builtin::IntegerToByteString,
            "byteStringToInteger" => Builtin::ByteStringToInteger,
            "andByteString" => Builtin::AndByteString,
            "orByteString" => Builtin::OrByteString,
            "xorByteString" => Builtin::XorByteString,
            "complementByteString" => Builtin::ComplementByteString,
            "readBit" => Builtin::ReadBit,
            "writeBits" => Builtin::WriteBits,
            "replicateByte" => Builtin::ReplicateByte,
            "shiftByteString" => Builtin::ShiftByteString,
            "rotateByteString" => Builtin::RotateByteString,
            "countSetBits" => Builtin::CountSetBits,
            "findFirstSetBit" => Builtin::FindFirstSetBit,
            "ripemd_160" => Builtin::Ripemd_160,
            "expModInteger" => Builtin::ExpModInteger,
            "dropList" => Builtin::DropList,
            "lengthOfArray" => Builtin::LengthOfArray,
            "listToArray" => Builtin::ListToArray,
            "indexArray" => Builtin::IndexArray,
            "bls12_381_G1_multiScalarMul" => Builtin::Bls12_381_G1_multiScalarMul,
            "bls12_381_G2_multiScalarMul" => Builtin::Bls12_381_G2_multiScalarMul,
            "insertCoin" => Builtin::InsertCoin,
            "lookupCoin" => Builtin::LookupCoin,
            "unionValue" => Builtin::UnionValue,
            "valueContains" => Builtin::ValueContains,
            "valueData" => Builtin::ValueData,
            "unValueData" => Builtin::UnValueData,
            "scaleValue" => Builtin::ScaleValue,
            "ffiOpen" => Builtin::FfiOpen,
            "ffiSym" => Builtin::FfiSym,
            "ffiCall" => Builtin::FfiCall,
            "ffiAlloc" => Builtin::FfiAlloc,
            "ffiFree" => Builtin::FfiFree,
            "ffiRead" => Builtin::FfiRead,
            "ffiWrite" => Builtin::FfiWrite,
            "ffiLoad32" => Builtin::FfiLoad32,
            "ffiStore32" => Builtin::FfiStore32,
            "ffiLoadI8" => Builtin::FfiLoadI8,
            "ffiStore8" => Builtin::FfiStore8,
            "ffiLoadU8" => Builtin::FfiLoadU8,
            "ffiLoad16" => Builtin::FfiLoad16,
            "ffiStore16" => Builtin::FfiStore16,
            "ffiLoad64" => Builtin::FfiLoad64,
            "ffiStore64" => Builtin::FfiStore64,
            "f32Add" => Builtin::F32Add,
            "f32Sub" => Builtin::F32Sub,
            "f32Mul" => Builtin::F32Mul,
            "f32Div" => Builtin::F32Div,
            "f32Lt" => Builtin::F32Lt,
            "f64Add" => Builtin::F64Add,
            "f64Sub" => Builtin::F64Sub,
            "f64Mul" => Builtin::F64Mul,
            "f64Div" => Builtin::F64Div,
            "f64Lt" => Builtin::F64Lt,
            "memLoadI8" => Builtin::MemLoadI8,
            "memLoadU8" => Builtin::MemLoadU8,
            "memLoadI16" => Builtin::MemLoadI16,
            "memLoadU16" => Builtin::MemLoadU16,
            "memLoadI32" => Builtin::MemLoadI32,
            "memLoadU32" => Builtin::MemLoadU32,
            "memLoadI64" => Builtin::MemLoadI64,
            "memStore8" => Builtin::MemStore8,
            "memStore16" => Builtin::MemStore16,
            "memStore32" => Builtin::MemStore32,
            "memStore64" => Builtin::MemStore64,
            "memCopy" => Builtin::MemCopy,
            "memMove" => Builtin::MemMove,
            "memSet" => Builtin::MemSet,
            "memCmp" => Builtin::MemCmp,
            "memInit" => Builtin::MemInit,
            "i32Add" => Builtin::I32Add,
            "i32Sub" => Builtin::I32Sub,
            "i32Mul" => Builtin::I32Mul,
            "i32DivS" => Builtin::I32DivS,
            "i32DivU" => Builtin::I32DivU,
            "i32RemS" => Builtin::I32RemS,
            "i32RemU" => Builtin::I32RemU,
            "i32And" => Builtin::I32And,
            "i32Or" => Builtin::I32Or,
            "i32Xor" => Builtin::I32Xor,
            "i32Shl" => Builtin::I32Shl,
            "i32ShrU" => Builtin::I32ShrU,
            "i32Sar" => Builtin::I32Sar,
            "fixedMul16" => Builtin::FixedMul16,
            "fixedDiv16" => Builtin::FixedDiv16,
            _ => return None,
        })
    }

    /// Internal builtin id passed to runtime helpers: `0..=126` for the
    /// standard builtins, `127 + ext_id` (`127..=157`) for `uplcrane-v2`.
    pub const fn builtin_id(self) -> u32 {
        self as u16 as u32
    }

    /// `Some(ext_id)` for `uplcrane-v2` builtins (`ext_id` 0..=30), else `None`.
    pub const fn ext_id(self) -> Option<u32> {
        let id = self.builtin_id();
        if id >= 127 {
            Some(id - 127)
        } else {
            None
        }
    }

    pub const fn is_extended(self) -> bool {
        self.builtin_id() >= 127
    }

    /// 7-bit Flat tag: the standard tag `0..=126`, or the escape `127`
    /// for extended builtins (followed by a LEB128 `ext_id`).
    pub const fn flat_tag(self) -> u8 {
        let id = self.builtin_id();
        if id >= 127 { 127 } else { id as u8 }
    }

    pub const fn from_flat_tag(tag: u8) -> Option<Self> {
        if tag <= 126 {
            // Safety: `Builtin` has contiguous repr(u16) discriminants 0..=157.
            Some(unsafe { std::mem::transmute::<u16, Builtin>(tag as u16) })
        } else {
            None
        }
    }

    pub const fn from_builtin_id(id: u32) -> Option<Self> {
        if id <= 157 {
            // Safety: discriminants are contiguous 0..=157.
            Some(unsafe { std::mem::transmute::<u16, Builtin>(id as u16) })
        } else {
            None
        }
    }

    pub const fn from_ext_id(ext_id: u32) -> Option<Self> {
        if ext_id <= 30 {
            Self::from_builtin_id(127 + ext_id)
        } else {
            None
        }
    }
}

impl fmt::Display for Builtin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExBudget {
    pub cpu: i64,
    pub mem: i64,
}

impl ExBudget {
    pub const fn new(cpu: i64, mem: i64) -> Self {
        Self { cpu, mem }
    }

    pub const fn default_budget() -> Self {
        Self {
            cpu: 10_000_000_000,
            mem: 14_000_000,
        }
    }

    pub const fn unlimited() -> Self {
        Self {
            cpu: i64::MAX / 2,
            mem: i64::MAX / 2,
        }
    }
}

/// Deterministic machine step and builtin costs shared by CEK and budgeted JIT.
pub mod cost {
    use super::Builtin;

    pub const STEP_CPU: i64 = 16_000;
    pub const STEP_MEM: i64 = 100;

    pub const fn builtin_cost(b: Builtin) -> (i64, i64) {
        match b {
            Builtin::Sha2_256
            | Builtin::Sha3_256
            | Builtin::Blake2b_256
            | Builtin::Keccak_256
            | Builtin::Blake2b_224
            | Builtin::Ripemd_160 => (200_000, 4),
            Builtin::VerifyEd25519Signature
            | Builtin::VerifyEcdsaSecp256k1Signature
            | Builtin::VerifySchnorrSecp256k1Signature => (1_000_000, 10),
            _ => (100_000, 32),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvalError {
    ExplicitError,
    TypeError(String),
    OutOfBudget,
    UnboundVariable(String),
    BuiltinError(String),
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EvalError::ExplicitError => write!(f, "explicit (error) encountered"),
            EvalError::TypeError(msg) => write!(f, "type error: {msg}"),
            EvalError::OutOfBudget => write!(f, "execution budget exhausted"),
            EvalError::UnboundVariable(name) => write!(f, "unbound variable: {name}"),
            EvalError::BuiltinError(msg) => write!(f, "builtin error: {msg}"),
        }
    }
}

impl std::error::Error for EvalError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputValue {
    Constant(Constant),
    Closure,
    Delay,
    Builtin(Builtin),
    Constr(u64, Vec<OutputValue>),
}

impl fmt::Display for OutputValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OutputValue::Constant(c) => write!(f, "(con {} {c})", c.typ()),
            OutputValue::Closure => write!(f, "<closure>"),
            OutputValue::Delay => write!(f, "<delay>"),
            OutputValue::Builtin(b) => write!(f, "(builtin {b})"),
            OutputValue::Constr(tag, fields) => {
                write!(f, "(constr {tag}")?;
                for field in fields {
                    write!(f, " {field}")?;
                }
                write!(f, ")")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalResult {
    pub value: Result<OutputValue, EvalError>,
    pub budget_spent: ExBudget,
    pub logs: Vec<String>,
}
