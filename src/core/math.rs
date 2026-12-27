//! Shared deterministic hashing and math helpers.

/// Fast, deterministic 32-bit integer hash (Murmur3-style avalanche finalizer).
#[inline]
pub const fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_u32_is_deterministic_and_avalanched() {
        assert_eq!(hash_u32(42), hash_u32(42));
        assert_ne!(hash_u32(0), hash_u32(1));
        assert_ne!(hash_u32(1), hash_u32(2));
    }
}
