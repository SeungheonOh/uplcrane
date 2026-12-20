use blake2::digest::consts::{U28, U32};
use blake2::{Blake2b, Digest as _};
#[cfg(feature = "verify")]
use ed25519_dalek::{Signature as EdSignature, VerifyingKey as EdVerifyingKey};
#[cfg(feature = "verify")]
use k256::ecdsa::signature::hazmat::PrehashVerifier;
#[cfg(feature = "verify")]
use k256::ecdsa::{Signature as EcdsaSig, VerifyingKey as EcdsaVk};
#[cfg(feature = "verify")]
use k256::schnorr::{Signature as SchnorrSig, VerifyingKey as SchnorrVk};
use num_bigint::{BigInt, Sign};
use num_traits::{One, Signed, ToPrimitive, Zero};
use ripemd::Ripemd160;
use sha2::Sha256;
use sha3::{Keccak256, Sha3_256};
use std::collections::BTreeMap;

use crate::ast::{BlsG1, BlsG2, BlsMlResult, EvalError, PlutusData, PlutusValue};

const CIP121_MAX_OUTPUT_LEN: usize = 8192;
const VALUE_DATA_MAX_SIZE: usize = 40_000;

/// Haskell `div` and `mod` (round quotient toward -infinity).
pub fn div_mod_floor(a: &BigInt, b: &BigInt) -> Result<(BigInt, BigInt), EvalError> {
    if b.is_zero() {
        return Err(EvalError::BuiltinError("division by zero".into()));
    }
    let q = a / b;
    let r = a % b;
    // Adjust toward -infinity if remainder is non-zero and has opposite sign to divisor.
    if !r.is_zero() && (r.is_negative() != b.is_negative()) {
        Ok((q - 1, r + b))
    } else {
        Ok((q, r))
    }
}

/// Haskell `quot` and `rem` (round quotient toward 0).
pub fn quot_rem_trunc(a: &BigInt, b: &BigInt) -> Result<(BigInt, BigInt), EvalError> {
    if b.is_zero() {
        return Err(EvalError::BuiltinError("division by zero".into()));
    }
    Ok((a / b, a % b))
}

/// Fast i64 Haskell `div` (floor toward -infinity) for fixnums.
pub fn i64_div_floor(a: i64, b: i64) -> Result<i64, EvalError> {
    if b == 0 {
        return Err(EvalError::BuiltinError("division by zero".into()));
    }
    if a == i64::MIN && b == -1 {
        let (q, _) = div_mod_floor(&BigInt::from(a), &BigInt::from(b))?;
        return Ok(q.to_i64().unwrap());
    }
    let q = a / b;
    let r = a % b;
    if r != 0 && ((r < 0) != (b < 0)) {
        Ok(q - 1)
    } else {
        Ok(q)
    }
}

/// Fast i64 Haskell `mod` (same sign as divisor) for fixnums.
pub fn i64_mod_floor(a: i64, b: i64) -> Result<i64, EvalError> {
    if b == 0 {
        return Err(EvalError::BuiltinError("division by zero".into()));
    }
    let r = a % b;
    if r != 0 && ((r < 0) != (b < 0)) {
        Ok(r + b)
    } else {
        Ok(r)
    }
}

/// IEEE-754 `f32` ops on raw 32-bit patterns (inputs already validated to `0..2^32`).
pub fn f32_add(a: u32, b: u32) -> u32 {
    (f32::from_bits(a) + f32::from_bits(b)).to_bits()
}
pub fn f32_sub(a: u32, b: u32) -> u32 {
    (f32::from_bits(a) - f32::from_bits(b)).to_bits()
}
pub fn f32_mul(a: u32, b: u32) -> u32 {
    (f32::from_bits(a) * f32::from_bits(b)).to_bits()
}
pub fn f32_div(a: u32, b: u32) -> u32 {
    (f32::from_bits(a) / f32::from_bits(b)).to_bits()
}
pub fn f32_lt(a: u32, b: u32) -> bool {
    f32::from_bits(a) < f32::from_bits(b)
}

/// IEEE-754 `f64` ops on raw 64-bit patterns carried as signed `i64` two's-complement.
pub fn f64_add(a: i64, b: i64) -> i64 {
    (f64::from_bits(a as u64) + f64::from_bits(b as u64)).to_bits() as i64
}
pub fn f64_sub(a: i64, b: i64) -> i64 {
    (f64::from_bits(a as u64) - f64::from_bits(b as u64)).to_bits() as i64
}
pub fn f64_mul(a: i64, b: i64) -> i64 {
    (f64::from_bits(a as u64) * f64::from_bits(b as u64)).to_bits() as i64
}
pub fn f64_div(a: i64, b: i64) -> i64 {
    (f64::from_bits(a as u64) / f64::from_bits(b as u64)).to_bits() as i64
}
pub fn f64_lt(a: i64, b: i64) -> bool {
    f64::from_bits(a as u64) < f64::from_bits(b as u64)
}

pub fn cons_bytestring(byte: &BigInt, bs: &[u8]) -> Result<Vec<u8>, EvalError> {
    let b = byte.to_u8().ok_or_else(|| {
        EvalError::BuiltinError(format!("consByteString byte out of Word8 range: {byte}"))
    })?;
    let mut out = Vec::with_capacity(bs.len() + 1);
    out.push(b);
    out.extend_from_slice(bs);
    Ok(out)
}

pub fn slice_bytestring(start: &BigInt, len: &BigInt, bs: &[u8]) -> Vec<u8> {
    if len <= &BigInt::zero() {
        return Vec::new();
    }
    let from_idx = if start <= &BigInt::zero() {
        0usize
    } else {
        match start.to_usize() {
            Some(s) if s < bs.len() => s,
            _ => return Vec::new(),
        }
    };
    let take_len = len.to_usize().unwrap_or(bs.len());
    let to_idx = from_idx.saturating_add(take_len).min(bs.len());
    bs[from_idx..to_idx].to_vec()
}

pub fn index_bytestring(bs: &[u8], idx: &BigInt) -> Result<u8, EvalError> {
    match idx.to_usize() {
        Some(i) if i < bs.len() => Ok(bs[i]),
        _ => Err(EvalError::BuiltinError(format!(
            "bytestring index out of bounds: {idx} (len {})",
            bs.len()
        ))),
    }
}

pub fn sha2_256(bs: &[u8]) -> Vec<u8> {
    Sha256::digest(bs).to_vec()
}

pub fn sha3_256(bs: &[u8]) -> Vec<u8> {
    Sha3_256::digest(bs).to_vec()
}

pub fn keccak_256(bs: &[u8]) -> Vec<u8> {
    Keccak256::digest(bs).to_vec()
}

pub fn blake2b_256(bs: &[u8]) -> Vec<u8> {
    let mut hasher = Blake2b::<U32>::new();
    hasher.update(bs);
    hasher.finalize().to_vec()
}

pub fn blake2b_224(bs: &[u8]) -> Vec<u8> {
    let mut hasher = Blake2b::<U28>::new();
    hasher.update(bs);
    hasher.finalize().to_vec()
}

pub fn ripemd_160(bs: &[u8]) -> Vec<u8> {
    Ripemd160::digest(bs).to_vec()
}

pub fn decode_utf8(bs: &[u8]) -> Result<String, EvalError> {
    std::str::from_utf8(bs)
        .map(|s| s.to_owned())
        .map_err(|e| EvalError::BuiltinError(format!("invalid UTF-8: {e}")))
}

#[cfg(feature = "verify")]
mod verify_imp {
    use super::*;
pub fn verify_ed25519_signature(vk: &[u8], msg: &[u8], sig: &[u8]) -> Result<bool, EvalError> {
    let vk_arr: &[u8; 32] = vk.try_into().map_err(|_| {
        EvalError::BuiltinError(format!(
            "verifyEd25519Signature invalid verifying key length: {}",
            vk.len()
        ))
    })?;
    let sig_arr: &[u8; 64] = sig.try_into().map_err(|_| {
        EvalError::BuiltinError(format!(
            "verifyEd25519Signature invalid signature length: {}",
            sig.len()
        ))
    })?;
    let Ok(verifying_key) = EdVerifyingKey::from_bytes(vk_arr) else {
        return Ok(false);
    };
    let signature = EdSignature::from_bytes(sig_arr);
    Ok(verifying_key.verify_strict(msg, &signature).is_ok())
}

pub fn verify_ecdsa_secp256k1_signature(
    vk: &[u8],
    msg: &[u8],
    sig: &[u8],
) -> Result<bool, EvalError> {
    if vk.len() != 33 {
        return Err(EvalError::BuiltinError(format!(
            "verifyEcdsaSecp256k1Signature invalid key length: {}",
            vk.len()
        )));
    }
    let verifying_key = EcdsaVk::from_sec1_bytes(vk).map_err(|_| {
        EvalError::BuiltinError("verifyEcdsaSecp256k1Signature invalid verification key".into())
    })?;
    if sig.len() != 64 {
        return Err(EvalError::BuiltinError(format!(
            "verifyEcdsaSecp256k1Signature invalid signature length: {}",
            sig.len()
        )));
    }
    let signature = EcdsaSig::from_slice(sig).map_err(|_| {
        EvalError::BuiltinError("verifyEcdsaSecp256k1Signature invalid signature".into())
    })?;
    if msg.len() != 32 {
        return Err(EvalError::BuiltinError(format!(
            "verifyEcdsaSecp256k1Signature invalid message hash length: {}",
            msg.len()
        )));
    }
    Ok(verifying_key.verify_prehash(msg, &signature).is_ok())
}

pub fn verify_schnorr_secp256k1_signature(
    vk: &[u8],
    msg: &[u8],
    sig: &[u8],
) -> Result<bool, EvalError> {
    if vk.len() != 32 {
        return Err(EvalError::BuiltinError(format!(
            "verifySchnorrSecp256k1Signature invalid key length: {}",
            vk.len()
        )));
    }
    let verifying_key = SchnorrVk::from_bytes(vk).map_err(|_| {
        EvalError::BuiltinError("verifySchnorrSecp256k1Signature invalid verification key".into())
    })?;
    if sig.len() != 64 {
        return Err(EvalError::BuiltinError(format!(
            "verifySchnorrSecp256k1Signature invalid signature length: {}",
            sig.len()
        )));
    }
    let Ok(signature) = SchnorrSig::try_from(sig) else {
        return Ok(false);
    };
    Ok(verifying_key.verify_raw(msg, &signature).is_ok())
}


}
#[cfg(feature = "verify")]
pub use verify_imp::*;

#[cfg(not(feature = "verify"))]
pub fn verify_ed25519_signature(_vk: &[u8], _msg: &[u8], _sig: &[u8]) -> Result<bool, EvalError> {
    Err(EvalError::BuiltinError("verifyEd25519Signature unavailable without the `verify` feature".into()))
}
#[cfg(not(feature = "verify"))]
pub fn verify_ecdsa_secp256k1_signature(_vk: &[u8], _msg: &[u8], _sig: &[u8]) -> Result<bool, EvalError> {
    Err(EvalError::BuiltinError("verifyEcdsaSecp256k1Signature unavailable without the `verify` feature".into()))
}
#[cfg(not(feature = "verify"))]
pub fn verify_schnorr_secp256k1_signature(_vk: &[u8], _msg: &[u8], _sig: &[u8]) -> Result<bool, EvalError> {
    Err(EvalError::BuiltinError("verifySchnorrSecp256k1Signature unavailable without the `verify` feature".into()))
}
// =========================================================================
// Canonical PlutusData CBOR serialisation (matching PlutusCore.Data)
// =========================================================================

fn cbor_head(out: &mut Vec<u8>, major: u8, val: u64) {
    let m = major << 5;
    if val < 24 {
        out.push(m | (val as u8));
    } else if val <= u8::MAX as u64 {
        out.push(m | 24);
        out.push(val as u8);
    } else if val <= u16::MAX as u64 {
        out.push(m | 25);
        out.extend_from_slice(&(val as u16).to_be_bytes());
    } else if val <= u32::MAX as u64 {
        out.push(m | 26);
        out.extend_from_slice(&(val as u32).to_be_bytes());
    } else {
        out.push(m | 27);
        out.extend_from_slice(&val.to_be_bytes());
    }
}

fn cbor_bytes_chunked(out: &mut Vec<u8>, bs: &[u8]) {
    if bs.len() <= 64 {
        cbor_head(out, 2, bs.len() as u64);
        out.extend_from_slice(bs);
    } else {
        out.push(0x5f); // indefinite byte string
        for chunk in bs.chunks(64) {
            cbor_head(out, 2, chunk.len() as u64);
            out.extend_from_slice(chunk);
        }
        out.push(0xff);
    }
}

fn cbor_data_list(out: &mut Vec<u8>, items: &[PlutusData]) {
    if items.is_empty() {
        cbor_head(out, 4, 0);
    } else {
        out.push(0x9f); // Haskell Serialise [Data] uses indefinite list when non-empty
        for item in items {
            cbor_encode_data(item, out);
        }
        out.push(0xff);
    }
}

fn cbor_encode_data(data: &PlutusData, out: &mut Vec<u8>) {
    match data {
        PlutusData::Constr(tag, fields) => {
            if *tag < 7 {
                cbor_head(out, 6, 121 + *tag);
            } else if *tag < 128 {
                cbor_head(out, 6, 1280 + (*tag - 7));
            } else {
                cbor_head(out, 6, 102);
                cbor_head(out, 4, 2);
                cbor_head(out, 0, *tag);
            }
            cbor_data_list(out, fields);
        }
        PlutusData::Map(entries) => {
            cbor_head(out, 5, entries.len() as u64);
            for (k, v) in entries {
                cbor_encode_data(k, out);
                cbor_encode_data(v, out);
            }
        }
        PlutusData::List(items) => cbor_data_list(out, items),
        PlutusData::Integer(n) => {
            if !n.is_negative() {
                if let Some(v) = n.to_u64() {
                    cbor_head(out, 0, v);
                    return;
                }
                let mag = n.to_bytes_be().1;
                cbor_head(out, 6, 2);
                cbor_bytes_chunked(out, &mag);
            } else {
                let neg_m1: BigInt = -n - 1;
                if let Some(v) = neg_m1.to_u64() {
                    cbor_head(out, 1, v);
                    return;
                }
                let mag_m1 = neg_m1.to_bytes_be().1;
                cbor_head(out, 6, 3);
                cbor_bytes_chunked(out, &mag_m1);
            }
        }
        PlutusData::Bytes(bs) => cbor_bytes_chunked(out, bs),
    }
}

pub fn serialise_data(data: &PlutusData) -> Vec<u8> {
    let mut out = Vec::new();
    cbor_encode_data(data, &mut out);
    out
}

// =========================================================================
// BLS12-381 Builtins
// =========================================================================

fn check_msm_scalar_bounds(s: &BigInt) -> Result<(), EvalError> {
    // [-2^4095, 2^4095 - 1]: bit_count <= 4095 for positive, and <= 4096 only for exact -2^4095.
    if s.sign() == Sign::Minus {
        let abs = s.magnitude();
        if abs.bits() > 4096 || (abs.bits() == 4096 && abs.count_ones() != 1) {
            return Err(EvalError::BuiltinError(
                "BLS12-381 scalar out of 512-byte signed bounds".into(),
            ));
        }
    } else if s.bits() > 4095 {
        return Err(EvalError::BuiltinError(
            "BLS12-381 scalar out of 512-byte signed bounds".into(),
        ));
    }
    Ok(())
}

/// Scalar subgroup order r of BLS12-381 (255-bit prime):
/// 0x73eda753299d7d483339d80809a1d80553bda402fffe5bfeffffffff00000001
fn bls_scalar_mod_r_le(s: &BigInt) -> ([u8; 32], bool) {
    // BLS12-381 r in big-endian
    const R_BE: [u8; 32] = [
        0x73, 0xed, 0xa7, 0x53, 0x29, 0x9d, 0x7d, 0x48, 0x33, 0x39, 0xd8, 0x08, 0x09, 0xa1, 0xd8,
        0x05, 0x53, 0xbd, 0xa4, 0x02, 0xff, 0xfe, 0x5b, 0xfe, 0xff, 0xff, 0xff, 0xff, 0x00, 0x00,
        0x00, 0x01,
    ];
    let r = BigInt::from_bytes_be(Sign::Plus, &R_BE);
    let neg = s.is_negative();
    let mag = if neg { (-s) % &r } else { s % &r };
    let (_, mut le) = mag.to_bytes_le();
    le.resize(32, 0);
    let mut out = [0u8; 32];
    out.copy_from_slice(&le[..32]);
    (out, neg)
}

#[cfg(feature = "bls")]
mod bls_imp {
    use super::{bls_scalar_mod_r_le, check_msm_scalar_bounds};
    use crate::ast::{BlsG1, BlsG2, BlsMlResult, EvalError};
    use num_bigint::BigInt;
    use num_traits::Zero;
pub fn bls_g1_add(a: &BlsG1, b: &BlsG1) -> BlsG1 {
    let mut out = blst::blst_p1::default();
    unsafe { blst::blst_p1_add_or_double(&mut out, &a.0, &b.0) };
    BlsG1(out)
}

pub fn bls_g1_neg(a: &BlsG1) -> BlsG1 {
    let mut out = a.0;
    unsafe { blst::blst_p1_cneg(&mut out, true) };
    BlsG1(out)
}

pub fn bls_g1_scalar_mul(s: &BigInt, p: &BlsG1) -> Result<BlsG1, EvalError> {
    check_msm_scalar_bounds(s)?;
    let (le, neg) = bls_scalar_mod_r_le(s);
    let mut out = blst::blst_p1::default();
    unsafe {
        blst::blst_p1_mult(&mut out, &p.0, le.as_ptr(), 255);
        if neg {
            blst::blst_p1_cneg(&mut out, true);
        }
    }
    Ok(BlsG1(out))
}

pub fn bls_g1_hash_to_group(msg: &[u8], dst: &[u8]) -> Result<BlsG1, EvalError> {
    if dst.len() > 255 {
        return Err(EvalError::BuiltinError(
            "bls12_381_G1_hashToGroup: DST length exceeds 255 bytes".into(),
        ));
    }
    let mut out = blst::blst_p1::default();
    unsafe {
        blst::blst_hash_to_g1(
            &mut out,
            msg.as_ptr(),
            msg.len(),
            dst.as_ptr(),
            dst.len(),
            std::ptr::null(),
            0,
        );
    }
    Ok(BlsG1(out))
}

pub fn bls_g1_msm(scalars: &[BigInt], points: &[BlsG1]) -> Result<BlsG1, EvalError> {
    for s in scalars {
        check_msm_scalar_bounds(s)?;
    }
    let mut acc = BlsG1::zero();
    for (s, p) in scalars.iter().zip(points.iter()) {
        if !s.is_zero() {
            let term = bls_g1_scalar_mul(s, p)?;
            acc = bls_g1_add(&acc, &term);
        }
    }
    Ok(acc)
}

pub fn bls_g2_add(a: &BlsG2, b: &BlsG2) -> BlsG2 {
    let mut out = blst::blst_p2::default();
    unsafe { blst::blst_p2_add_or_double(&mut out, &a.0, &b.0) };
    BlsG2(out)
}

pub fn bls_g2_neg(a: &BlsG2) -> BlsG2 {
    let mut out = a.0;
    unsafe { blst::blst_p2_cneg(&mut out, true) };
    BlsG2(out)
}

pub fn bls_g2_scalar_mul(s: &BigInt, p: &BlsG2) -> Result<BlsG2, EvalError> {
    check_msm_scalar_bounds(s)?;
    let (le, neg) = bls_scalar_mod_r_le(s);
    let mut out = blst::blst_p2::default();
    unsafe {
        blst::blst_p2_mult(&mut out, &p.0, le.as_ptr(), 255);
        if neg {
            blst::blst_p2_cneg(&mut out, true);
        }
    }
    Ok(BlsG2(out))
}

pub fn bls_g2_hash_to_group(msg: &[u8], dst: &[u8]) -> Result<BlsG2, EvalError> {
    if dst.len() > 255 {
        return Err(EvalError::BuiltinError(
            "bls12_381_G2_hashToGroup: DST length exceeds 255 bytes".into(),
        ));
    }
    let mut out = blst::blst_p2::default();
    unsafe {
        blst::blst_hash_to_g2(
            &mut out,
            msg.as_ptr(),
            msg.len(),
            dst.as_ptr(),
            dst.len(),
            std::ptr::null(),
            0,
        );
    }
    Ok(BlsG2(out))
}

pub fn bls_g2_msm(scalars: &[BigInt], points: &[BlsG2]) -> Result<BlsG2, EvalError> {
    for s in scalars {
        check_msm_scalar_bounds(s)?;
    }
    let mut acc = BlsG2::zero();
    for (s, p) in scalars.iter().zip(points.iter()) {
        if !s.is_zero() {
            let term = bls_g2_scalar_mul(s, p)?;
            acc = bls_g2_add(&acc, &term);
        }
    }
    Ok(acc)
}

pub fn bls_miller_loop(p: &BlsG1, q: &BlsG2) -> BlsMlResult {
    let mut p_aff = blst::blst_p1_affine::default();
    let mut q_aff = blst::blst_p2_affine::default();
    let mut fp12 = Box::new(blst::blst_fp12::default());
    unsafe {
        blst::blst_p1_to_affine(&mut p_aff, &p.0);
        blst::blst_p2_to_affine(&mut q_aff, &q.0);
        blst::blst_miller_loop(&mut *fp12, &q_aff, &p_aff);
    }
    BlsMlResult(fp12)
}

pub fn bls_mul_ml_result(a: &BlsMlResult, b: &BlsMlResult) -> BlsMlResult {
    let mut fp12 = Box::new(blst::blst_fp12::default());
    unsafe {
        blst::blst_fp12_mul(&mut *fp12, &*a.0, &*b.0);
    }
    BlsMlResult(fp12)
}

pub fn bls_final_verify(a: &BlsMlResult, b: &BlsMlResult) -> bool {
    unsafe { blst::blst_fp12_finalverify(&*a.0, &*b.0) }
}


}
#[cfg(feature = "bls")]
pub use bls_imp::*;

#[cfg(not(feature = "bls"))]
pub fn bls_unavailable() -> EvalError {
    EvalError::BuiltinError("BLS12-381 builtins unavailable without the `bls` feature".into())
}
#[cfg(not(feature = "bls"))]
pub fn bls_g1_add(_a: &BlsG1, _b: &BlsG1) -> BlsG1 { BlsG1::zero() }
#[cfg(not(feature = "bls"))]
pub fn bls_g1_neg(_a: &BlsG1) -> BlsG1 { BlsG1::zero() }
#[cfg(not(feature = "bls"))]
pub fn bls_g1_scalar_mul(_s: &BigInt, _p: &BlsG1) -> Result<BlsG1, EvalError> { Err(bls_unavailable()) }
#[cfg(not(feature = "bls"))]
pub fn bls_g1_hash_to_group(_msg: &[u8], _dst: &[u8]) -> Result<BlsG1, EvalError> { Err(bls_unavailable()) }
#[cfg(not(feature = "bls"))]
pub fn bls_g1_msm(_scalars: &[BigInt], _points: &[BlsG1]) -> Result<BlsG1, EvalError> { Err(bls_unavailable()) }
#[cfg(not(feature = "bls"))]
pub fn bls_g2_add(_a: &BlsG2, _b: &BlsG2) -> BlsG2 { BlsG2::zero() }
#[cfg(not(feature = "bls"))]
pub fn bls_g2_neg(_a: &BlsG2) -> BlsG2 { BlsG2::zero() }
#[cfg(not(feature = "bls"))]
pub fn bls_g2_scalar_mul(_s: &BigInt, _p: &BlsG2) -> Result<BlsG2, EvalError> { Err(bls_unavailable()) }
#[cfg(not(feature = "bls"))]
pub fn bls_g2_hash_to_group(_msg: &[u8], _dst: &[u8]) -> Result<BlsG2, EvalError> { Err(bls_unavailable()) }
#[cfg(not(feature = "bls"))]
pub fn bls_g2_msm(_scalars: &[BigInt], _points: &[BlsG2]) -> Result<BlsG2, EvalError> { Err(bls_unavailable()) }
#[cfg(not(feature = "bls"))]
pub fn bls_miller_loop(_p: &BlsG1, _q: &BlsG2) -> BlsMlResult { BlsMlResult(Box::new([0u8; 96])) }
#[cfg(not(feature = "bls"))]
pub fn bls_mul_ml_result(a: &BlsMlResult, _b: &BlsMlResult) -> BlsMlResult { BlsMlResult(Box::new(*a.0)) }
#[cfg(not(feature = "bls"))]
pub fn bls_final_verify(_a: &BlsMlResult, _b: &BlsMlResult) -> bool { false }

// =========================================================================
// CIP-121 / CIP-122 / CIP-123 Bitwise & Integer<->ByteString
// =========================================================================

pub fn integer_to_bytestring(
    big_endian: bool,
    requested_len: &BigInt,
    input: &BigInt,
) -> Result<Vec<u8>, EvalError> {
    if requested_len.is_negative() {
        return Err(EvalError::BuiltinError(
            "integerToByteString: negative length".into(),
        ));
    }
    if requested_len > &BigInt::from(CIP121_MAX_OUTPUT_LEN) {
        return Err(EvalError::BuiltinError(
            "integerToByteString: length exceeds 8192".into(),
        ));
    }
    if input.is_negative() {
        return Err(EvalError::BuiltinError(
            "integerToByteString: negative input integer".into(),
        ));
    }
    let req = requested_len.to_usize().unwrap();
    if input.is_zero() {
        return Ok(vec![0u8; req]);
    }
    let bytes_raw = if big_endian {
        input.to_bytes_be().1
    } else {
        input.to_bytes_le().1
    };
    if req == 0 {
        if bytes_raw.len() > CIP121_MAX_OUTPUT_LEN {
            return Err(EvalError::BuiltinError(
                "integerToByteString: input exceeds 8192 bytes".into(),
            ));
        }
        return Ok(bytes_raw);
    }
    if bytes_raw.len() > req {
        return Err(EvalError::BuiltinError(
            "integerToByteString: cannot fit integer into requested bytes".into(),
        ));
    }
    let mut out = vec![0u8; req];
    if big_endian {
        let start = req - bytes_raw.len();
        out[start..].copy_from_slice(&bytes_raw);
    } else {
        out[..bytes_raw.len()].copy_from_slice(&bytes_raw);
    }
    Ok(out)
}

pub fn bytestring_to_integer(big_endian: bool, bs: &[u8]) -> BigInt {
    if bs.is_empty() {
        return BigInt::zero();
    }
    if big_endian {
        BigInt::from_bytes_be(Sign::Plus, bs)
    } else {
        BigInt::from_bytes_le(Sign::Plus, bs)
    }
}

pub fn binary_bitwise(op: u8, pad: bool, a: &[u8], b: &[u8]) -> Vec<u8> {
    let (shorter, longer) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let out_len = if pad { longer.len() } else { shorter.len() };
    let mut out = Vec::with_capacity(out_len);
    for i in 0..shorter.len() {
        let v = match op {
            0 => a[i] & b[i],
            1 => a[i] | b[i],
            _ => a[i] ^ b[i],
        };
        out.push(v);
    }
    if pad && longer.len() > shorter.len() {
        out.extend_from_slice(&longer[shorter.len()..]);
    }
    out
}

pub fn complement_bytestring(bs: &[u8]) -> Vec<u8> {
    bs.iter().map(|&b| !b).collect()
}

pub fn read_bit(bs: &[u8], idx: &BigInt) -> Result<bool, EvalError> {
    let bit_len = BigInt::from(bs.len()) * 8;
    if idx.is_negative() || idx >= &bit_len {
        return Err(EvalError::BuiltinError(format!(
            "readBit: index out of bounds: {idx}"
        )));
    }
    let ix = idx.to_usize().unwrap();
    let big_ix = ix / 8;
    let little_ix = ix % 8;
    let flip_ix = bs.len() - big_ix - 1;
    Ok(((bs[flip_ix] >> little_ix) & 1) != 0)
}

pub fn write_bits(bs: &[u8], indices: &[BigInt], bit: bool) -> Result<Vec<u8>, EvalError> {
    if indices.is_empty() {
        return Ok(bs.to_vec());
    }
    let bit_len = BigInt::from(bs.len()) * 8;
    let mut out = bs.to_vec();
    for idx in indices {
        if idx.is_negative() || idx >= &bit_len {
            return Err(EvalError::BuiltinError(format!(
                "writeBits: index out of bounds: {idx}"
            )));
        }
        let ix = idx.to_usize().unwrap();
        let big_ix = ix / 8;
        let little_ix = ix % 8;
        let flip_ix = out.len() - big_ix - 1;
        if bit {
            out[flip_ix] |= 1 << little_ix;
        } else {
            out[flip_ix] &= !(1 << little_ix);
        }
    }
    Ok(out)
}

pub fn replicate_byte(len: &BigInt, byte: &BigInt) -> Result<Vec<u8>, EvalError> {
    let b = byte.to_u8().ok_or_else(|| {
        EvalError::BuiltinError(format!("replicateByte: byte out of Word8 range: {byte}"))
    })?;
    if len.is_negative() {
        return Err(EvalError::BuiltinError(
            "replicateByte: negative length".into(),
        ));
    }
    if len > &BigInt::from(CIP121_MAX_OUTPUT_LEN) {
        return Err(EvalError::BuiltinError(
            "replicateByte: length exceeds 8192".into(),
        ));
    }
    Ok(vec![b; len.to_usize().unwrap()])
}

pub fn shift_bytestring(bs: &[u8], shift: &BigInt) -> Result<Vec<u8>, EvalError> {
    let move_bits = shift.to_i64().ok_or_else(|| {
        EvalError::BuiltinError(format!("shiftByteString: shift out of Int64 bounds: {shift}"))
    })?;
    let len = bs.len();
    if len == 0 || move_bits == 0 {
        return Ok(bs.to_vec());
    }
    let bit_len = (len as u128) * 8;
    let mag_u128 = move_bits.unsigned_abs() as u128;
    if mag_u128 >= bit_len {
        return Ok(vec![0u8; len]);
    }
    let mag = mag_u128 as usize;
    let big = mag / 8;
    let small = (mag % 8) as u32;
    let mut out = vec![0u8; len];
    if move_bits < 0 {
        // Right shift toward lower byte/bit indices (MSB at index 0 moves right)
        let copy_len = len - big;
        out[big..len].copy_from_slice(&bs[..copy_len]);
        if small > 0 {
            let inv = 8 - small;
            let mask = (0xffu8) >> inv;
            for i in (big + 1..len).rev() {
                out[i] = (out[i] >> small) | ((out[i - 1] & mask) << inv);
            }
            out[big] >>= small;
        }
    } else {
        // Positive shift toward higher bit indices (left in big-endian bit order)
        let copy_len = len - big;
        out[..copy_len].copy_from_slice(&bs[big..len]);
        if small > 0 {
            let inv = 8 - small;
            let mask = (0xffu8) << inv;
            for i in 0..copy_len - 1 {
                out[i] = (out[i] << small) | ((out[i + 1] & mask) >> inv);
            }
            out[copy_len - 1] <<= small;
        }
    }
    Ok(out)
}

pub fn rotate_bytestring(bs: &[u8], rot: &BigInt) -> Result<Vec<u8>, EvalError> {
    let rot_i64 = rot.to_i64().ok_or_else(|| {
        EvalError::BuiltinError(format!("rotateByteString: rotation out of Int64 bounds: {rot}"))
    })?;
    let len = bs.len();
    if len == 0 {
        return Ok(Vec::new());
    }
    let bit_len = (len as i128) * 8;
    let r = (rot_i64 as i128).rem_euclid(bit_len) as usize;
    if r == 0 {
        return Ok(bs.to_vec());
    }
    let big = r / 8;
    let small = (r % 8) as u32;
    let mut out = vec![0u8; len];
    let first_len = len - big;
    out[..first_len].copy_from_slice(&bs[big..]);
    out[first_len..].copy_from_slice(&bs[..big]);
    if small > 0 {
        let inv = 8 - small;
        let mask = (0xffu8) << inv;
        let clone_first = out[0];
        for i in 0..len - 1 {
            out[i] = (out[i] << small) | ((out[i + 1] & mask) >> inv);
        }
        out[len - 1] = (out[len - 1] << small) | ((clone_first & mask) >> inv);
    }
    Ok(out)
}

pub fn count_set_bits(bs: &[u8]) -> usize {
    bs.iter().map(|b| b.count_ones() as usize).sum()
}

pub fn find_first_set_bit(bs: &[u8]) -> i64 {
    let mut acc = 0i64;
    for &b in bs.iter().rev() {
        if b == 0 {
            acc += 8;
        } else {
            return acc + (b.trailing_zeros() as i64);
        }
    }
    -1
}

// =========================================================================
// CIP-109 ExpModInteger
// =========================================================================

fn extended_gcd(a: BigInt, b: BigInt) -> (BigInt, BigInt, BigInt) {
    let (mut old_r, mut r) = (a, b);
    let (mut old_s, mut s) = (BigInt::one(), BigInt::zero());
    let (mut old_t, mut t) = (BigInt::zero(), BigInt::one());
    while !r.is_zero() {
        let q = &old_r / &r;
        let next_r = old_r - &q * &r;
        old_r = r;
        r = next_r;
        let next_s = old_s - &q * &s;
        old_s = s;
        s = next_s;
        let next_t = old_t - &q * &t;
        old_t = t;
        t = next_t;
    }
    (old_r, old_s, old_t)
}

fn mod_inverse(base: &BigInt, modulus: &BigInt) -> Option<BigInt> {
    let b_mod = ((base % modulus) + modulus) % modulus;
    let (g, x, _) = extended_gcd(b_mod, modulus.clone());
    if g != BigInt::one() {
        None
    } else {
        Some(((x % modulus) + modulus) % modulus)
    }
}

pub fn exp_mod_integer(b: &BigInt, e: &BigInt, m: &BigInt) -> Result<BigInt, EvalError> {
    // 8191-bit bounds from PlutusCore.Crypto.ExpMod
    if m <= &BigInt::zero() || m.bits() > 8191 {
        return Err(EvalError::BuiltinError("expModInteger: invalid modulus".into()));
    }
    if b.bits() > 8191 || (b.is_negative() && b.magnitude().bits() == 8192 && b.magnitude().count_ones() != 1) {
        return Err(EvalError::BuiltinError("expModInteger: base out of bounds".into()));
    }
    if e.bits() > 8191 || (e.is_negative() && e.magnitude().bits() == 8192 && e.magnitude().count_ones() != 1) {
        return Err(EvalError::BuiltinError("expModInteger: exponent out of bounds".into()));
    }
    // Strict parity with maxBoundI = 2^8191 - 1, minBoundI = -2^8191
    let limit = BigInt::one() << 8191;
    let min_b = -&limit;
    let max_b = &limit - BigInt::one();
    if b < &min_b || b > &max_b || e < &min_b || e > &max_b || m > &max_b {
        return Err(EvalError::BuiltinError("expModInteger: out of bounds".into()));
    }
    if m == &BigInt::one() {
        return Ok(BigInt::zero());
    }
    if e.is_negative() {
        if b.is_zero() {
            return Err(EvalError::BuiltinError("expModInteger: 0 is not invertible".into()));
        }
        let inv = mod_inverse(b, m).ok_or_else(|| {
            EvalError::BuiltinError("expModInteger: base is not invertible modulo m".into())
        })?;
        let pos_e = -e;
        Ok(inv.modpow(&pos_e, m))
    } else {
        let base_mod = ((b % m) + m) % m;
        Ok(base_mod.modpow(e, m))
    }
}

// =========================================================================
// CIP-153 Value Builtins
// =========================================================================

pub fn value_insert_coin(
    currency: &[u8],
    token: &[u8],
    amount: &BigInt,
    val: &PlutusValue,
) -> Result<PlutusValue, EvalError> {
    let mut next = val.clone();
    if amount.is_zero() {
        if let Some(inner) = next.map.get_mut(currency) {
            inner.remove(token);
            if inner.is_empty() {
                next.map.remove(currency);
            }
        }
        return Ok(next);
    }
    if currency.len() > PlutusValue::MAX_KEY_LEN {
        return Err(EvalError::BuiltinError(
            "insertCoin: currency symbol exceeds 32 bytes".into(),
        ));
    }
    if token.len() > PlutusValue::MAX_KEY_LEN {
        return Err(EvalError::BuiltinError(
            "insertCoin: token name exceeds 32 bytes".into(),
        ));
    }
    let qty = amount.to_i128().ok_or_else(|| {
        EvalError::BuiltinError("insertCoin: quantity out of i128 bounds".into())
    })?;
    next.map
        .entry(currency.to_vec())
        .or_default()
        .insert(token.to_vec(), qty);
    Ok(next)
}

pub fn value_lookup_coin(currency: &[u8], token: &[u8], val: &PlutusValue) -> BigInt {
    val.map
        .get(currency)
        .and_then(|inner| inner.get(token))
        .copied()
        .map(BigInt::from)
        .unwrap_or_else(BigInt::zero)
}

pub fn value_union(a: &PlutusValue, b: &PlutusValue) -> Result<PlutusValue, EvalError> {
    let mut out = a.map.clone();
    for (cs, inner_b) in &b.map {
        let inner_out = out.entry(cs.clone()).or_default();
        for (tn, &qb) in inner_b {
            let qa = inner_out.get(tn).copied().unwrap_or(0);
            let sum = qa.checked_add(qb).ok_or_else(|| {
                EvalError::BuiltinError("unionValue: quantity out of i128 bounds".into())
            })?;
            if sum == 0 {
                inner_out.remove(tn);
            } else {
                inner_out.insert(tn.clone(), sum);
            }
        }
        if inner_out.is_empty() {
            out.remove(cs);
        }
    }
    Ok(PlutusValue { map: out })
}

pub fn value_contains(a: &PlutusValue, b: &PlutusValue) -> Result<bool, EvalError> {
    if a.has_negative() {
        return Err(EvalError::BuiltinError(
            "valueContains: first value contains negative amounts".into(),
        ));
    }
    if b.has_negative() {
        return Err(EvalError::BuiltinError(
            "valueContains: second value contains negative amounts".into(),
        ));
    }
    if a.total_size() < b.total_size() {
        return Ok(false);
    }
    for (cs, inner_b) in &b.map {
        let Some(inner_a) = a.map.get(cs) else {
            return Ok(false);
        };
        for (tn, &qb) in inner_b {
            let qa = inner_a.get(tn).copied().unwrap_or(0);
            if qa < qb {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

pub fn value_to_data(v: &PlutusValue) -> Result<PlutusData, EvalError> {
    if v.total_size() > VALUE_DATA_MAX_SIZE {
        return Err(EvalError::BuiltinError(
            "valueData: maximum input size exceeded".into(),
        ));
    }
    let outer = v
        .map
        .iter()
        .map(|(cs, inner)| {
            let tokens = inner
                .iter()
                .map(|(tn, &q)| (PlutusData::Bytes(tn.clone()), PlutusData::Integer(BigInt::from(q))))
                .collect();
            (PlutusData::Bytes(cs.clone()), PlutusData::Map(tokens))
        })
        .collect();
    Ok(PlutusData::Map(outer))
}

pub fn un_value_data(d: &PlutusData) -> Result<PlutusValue, EvalError> {
    let PlutusData::Map(outer) = d else {
        return Err(EvalError::BuiltinError(
            "unValueData: expected Data::Map".into(),
        ));
    };
    let mut map: BTreeMap<Vec<u8>, BTreeMap<Vec<u8>, i128>> = BTreeMap::new();
    let mut prev_cs: Option<&[u8]> = None;
    for (k_cs, v_tokens) in outer {
        let PlutusData::Bytes(cs) = k_cs else {
            return Err(EvalError::BuiltinError("unValueData: currency must be B".into()));
        };
        if cs.len() > PlutusValue::MAX_KEY_LEN {
            return Err(EvalError::BuiltinError("unValueData: currency > 32 bytes".into()));
        }
        if let Some(prev) = prev_cs {
            if prev >= cs.as_slice() {
                return Err(EvalError::BuiltinError(
                    "unValueData: currency symbols not strictly ascending".into(),
                ));
            }
        }
        prev_cs = Some(cs.as_slice());

        let PlutusData::Map(tok_entries) = v_tokens else {
            return Err(EvalError::BuiltinError("unValueData: inner must be Map".into()));
        };
        if tok_entries.is_empty() {
            return Err(EvalError::BuiltinError("unValueData: empty inner map".into()));
        }
        let mut inner = BTreeMap::new();
        let mut prev_tn: Option<&[u8]> = None;
        for (k_tn, v_qty) in tok_entries {
            let PlutusData::Bytes(tn) = k_tn else {
                return Err(EvalError::BuiltinError("unValueData: token must be B".into()));
            };
            if tn.len() > PlutusValue::MAX_KEY_LEN {
                return Err(EvalError::BuiltinError("unValueData: token > 32 bytes".into()));
            }
            if let Some(prev) = prev_tn {
                if prev >= tn.as_slice() {
                    return Err(EvalError::BuiltinError(
                        "unValueData: token names not strictly ascending".into(),
                    ));
                }
            }
            prev_tn = Some(tn.as_slice());

            let PlutusData::Integer(q_big) = v_qty else {
                return Err(EvalError::BuiltinError("unValueData: quantity must be I".into()));
            };
            let q = q_big.to_i128().ok_or_else(|| {
                EvalError::BuiltinError("unValueData: quantity out of i128 bounds".into())
            })?;
            if q == 0 {
                return Err(EvalError::BuiltinError("unValueData: zero quantity".into()));
            }
            inner.insert(tn.clone(), q);
        }
        map.insert(cs.clone(), inner);
    }
    Ok(PlutusValue { map })
}

pub fn scale_value(c: &BigInt, v: &PlutusValue) -> Result<PlutusValue, EvalError> {
    if c.is_zero() {
        return Ok(PlutusValue::empty());
    }
    let scalar = c.to_i128().ok_or_else(|| {
        EvalError::BuiltinError("scaleValue: scalar out of i128 bounds".into())
    })?;
    let mut map = BTreeMap::new();
    for (cs, inner) in &v.map {
        let mut new_inner = BTreeMap::new();
        for (tn, &q) in inner {
            let prod = scalar.checked_mul(q).ok_or_else(|| {
                EvalError::BuiltinError("scaleValue: quantity overflow".into())
            })?;
            new_inner.insert(tn.clone(), prod);
        }
        map.insert(cs.clone(), new_inner);
    }
    Ok(PlutusValue { map })
}
