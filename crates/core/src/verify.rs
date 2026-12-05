//! A short code that identifies a mailbox, to compare out loud or on a printed card.
//!
//! The onion address already authenticates the service. The code lets a source check,
//! through a second channel (the outlet's website, social media, a business card),
//! that the address they were given is really the outlet's and not an impostor's.

use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

pub const CODE_WORDS: usize = 5;

pub fn code(onion: &str, recipient: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"valija/verify/v1\n");
    h.update(onion.trim().to_lowercase().as_bytes());
    h.update(b"\n");
    h.update(recipient.trim().as_bytes());
    let d = h.finalize();
    let list = bip39::Language::Spanish.word_list();
    let mut bits: u128 = 0;
    for b in &d[..9] {
        bits = (bits << 8) | *b as u128;
    }
    (0..CODE_WORDS).map(|i| list[((bits >> (72 - 11 * (i + 1))) & 0x7ff) as usize].nfc().collect::<String>()).collect::<Vec<_>>().join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_and_sensitive() {
        let a = code("abc.onion", "age1pq1x");
        assert_eq!(a, code(" ABC.onion ", "age1pq1x"));
        assert_ne!(a, code("abd.onion", "age1pq1x"));
        assert_ne!(a, code("abc.onion", "age1pq1y"));
        assert_eq!(a.split('-').count(), CODE_WORDS);
    }
}
