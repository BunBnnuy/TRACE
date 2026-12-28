//! Utilidades de resumen SHA-256 en hexadecimal minúsculo.

use sha2::{Digest, Sha256};

/// Calcula el SHA-256 de `bytes` como 64 caracteres hexadecimales minúsculos.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}
