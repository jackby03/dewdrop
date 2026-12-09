//! Article identifiers.
//!
//! Identifiers are directory names inside `articles/`, so they must be safe on
//! every filesystem and stable forever. The shape is
//! `YYYYMMDDTHHMMSSZ-xxxxxxxxxxxx` (6 to 12 hex digits), which sorts
//! chronologically and stays readable.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{Error, Result};
use crate::time;

static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Generate a fresh identifier. `seed` (usually the URL) only adds entropy; it
/// is not stored and does not need to be stable.
#[must_use]
pub fn new_id(seed: &str) -> String {
    let now = time::now();
    let mut hasher = DefaultHasher::new();
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default()
        .hash(&mut hasher);
    std::process::id().hash(&mut hasher);
    seed.hash(&mut hasher);
    // 48 bits: the old 24-bit suffix collided at ~10 000 entries created in the
    // same second (birthday paradox), and a collision overwrites a bookmark.
    let suffix = hasher.finish() & 0x0000_ffff_ffff_ffff;
    format!("{}-{suffix:012x}", time::compact_stamp(now))
}

/// Generate a short opaque identifier with a caller supplied prefix, used for
/// collections (`c_…`) and highlights (`h_…`).
#[must_use]
pub fn new_prefixed(prefix: &str, seed: &str) -> String {
    let mut hasher = DefaultHasher::new();
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default()
        .hash(&mut hasher);
    std::process::id().hash(&mut hasher);
    TOKEN_COUNTER
        .fetch_add(1, Ordering::Relaxed)
        .hash(&mut hasher);
    seed.hash(&mut hasher);
    let suffix = hasher.finish() as u32;
    format!("{prefix}{suffix:08x}")
}

/// Check the canonical `prefix` + 8 lowercase hex shape used by collections and
/// highlights (`c_1b9e04da`, `h_a1b2c3d4`).
#[must_use]
pub fn is_short_id(prefix: &str, id: &str) -> bool {
    let Some(hex) = id.strip_prefix(prefix) else {
        return false;
    };
    hex.len() == 8
        && hex
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// Check an identifier that is stored in JSON but never used as a path.
///
/// It is stricter than [`validate_id`] about separators because a collection or
/// highlight identifier is also accepted from the API.
pub fn validate_token(kind: &str, id: &str, max_len: usize) -> Result<()> {
    let invalid = |reason: &str| {
        Error::InvalidArgument(format!(
            "identificador de {kind} inválido: «{id}» ({reason})"
        ))
    };
    if id.is_empty() || id.len() > max_len {
        return Err(invalid("longitud fuera de rango"));
    }
    if id.starts_with('.') || id.contains("..") {
        return Err(invalid("no puede empezar por punto ni contener «..»"));
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(invalid("sólo se admiten letras, dígitos, «-», «_» y «.»"));
    }
    Ok(())
}

/// Check that `id` is usable as a single path component.
pub fn validate_id(id: &str) -> Result<()> {
    let invalid = |reason: &str| Error::InvalidId {
        id: format!("{id} ({reason})"),
    };
    if id.is_empty() || id.len() > 96 {
        return Err(invalid("longitud fuera de rango"));
    }
    if id.starts_with('.') || id.contains("..") {
        return Err(invalid("no puede empezar por punto ni contener «..»"));
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(invalid("sólo se admiten letras, dígitos, «-», «_» y «.»"));
    }
    Ok(())
}

/// True when the identifier follows the canonical generated shape.
#[must_use]
pub fn is_canonical(id: &str) -> bool {
    let Some((stamp, suffix)) = id.split_once('-') else {
        return false;
    };
    let stamp_ok = stamp.len() == 16
        && stamp.as_bytes().get(8) == Some(&b'T')
        && stamp.ends_with('Z')
        && stamp
            .chars()
            .enumerate()
            .all(|(i, c)| (i == 8 || i == 15) || c.is_ascii_digit());
    let suffix_ok = (6..=12).contains(&suffix.len())
        && suffix
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c.is_ascii_lowercase());
    stamp_ok && suffix_ok && !suffix.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_ids_are_valid_and_canonical() {
        let id = new_id("https://example.com/a");
        validate_id(&id).unwrap();
        assert!(is_canonical(&id), "{id}");
    }

    #[test]
    fn ids_are_unique_and_sortable() {
        let a = new_id("https://example.com/a");
        let b = new_id("https://example.com/a");
        assert_ne!(a, b);
        assert_eq!(a[..9], b[..9], "same second prefix");
    }

    #[test]
    fn generated_suffixes_are_wide_enough_for_bulk_imports() {
        let id = new_id("https://example.com/a");
        let suffix = id.split_once('-').unwrap().1;
        assert_eq!(suffix.len(), 12, "{id}");
        assert!(is_canonical(&id), "{id}");
    }

    #[test]
    fn rejects_traversal_and_separators() {
        for bad in ["", "..", ".hidden", "a/b", "a\\b", "a b", &"x".repeat(97)] {
            assert!(validate_id(bad).is_err(), "{bad:?} should be rejected");
        }
        assert!(validate_id("20261204T120000Z-abcdef").is_ok());
        assert!(validate_id("manual-id_1.2").is_ok());
    }

    #[test]
    fn canonical_shape_is_strict() {
        assert!(is_canonical("20261204T120000Z-abcdef"));
        assert!(!is_canonical("20261204T120000-abcdef"));
        assert!(!is_canonical("20261204T120000Z"));
        assert!(!is_canonical("manual-id"));
    }
}
