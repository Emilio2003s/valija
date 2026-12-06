//! A short code that identifies a mailbox, to compare out loud or on a printed card.
//!
//! The onion address already authenticates the service. The code lets a source check,
//! through a second channel (the outlet's website, social media, a business card),
//! that the address they were given is really the outlet's and not an impostor's.

use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

/// 8 words of 11 bits: 88 bits. A second mailbox with the same code would need about
/// 2^88 tries of a key, out of reach even for an attacker with a state's resources.
pub const CODE_WORDS: usize = 8;

pub fn code(onion: &str, recipient: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"valija/verify/v2\n");
    h.update(onion.trim().to_lowercase().as_bytes());
    h.update(b"\n");
    h.update(recipient.trim().as_bytes());
    let d = h.finalize();
    let list = bip39::Language::Spanish.word_list();
    let mut bits: u128 = 0;
    for b in &d[..11] {
        bits = (bits << 8) | *b as u128;
    }
    (0..CODE_WORDS).map(|i| list[((bits >> (88 - 11 * (i + 1))) & 0x7ff) as usize].nfc().collect::<String>()).collect::<Vec<_>>().join("-")
}

/// Whether a code someone typed or pasted is this mailbox's code. Accents, ñ, case,
/// Unicode form and separators (spaces, dashes, commas, line breaks) do not matter.
pub fn matches(typed: &str, onion: &str, recipient: &str) -> bool {
    let a: Vec<String> = crate::codename::split_words(typed).map(crate::codename::loose).collect();
    let real = code(onion, recipient);
    let b: Vec<String> = real.split('-').map(crate::codename::loose).collect();
    a == b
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

    #[test]
    fn typed_codes_match_loosely() {
        let real = code("abc.onion", "age1pq1x");
        assert!(matches(&real, "abc.onion", "age1pq1x"));
        let typed = crate::codename::loose(&real).to_uppercase().replace('-', " ");
        assert!(matches(&typed, "abc.onion", "age1pq1x"));
        let nfd: String = real.nfd().collect();
        assert!(matches(&nfd, "abc.onion", "age1pq1x"));
        let words: Vec<&str> = real.split('-').collect();
        assert!(matches(&format!("{}\n{}", words[..4].join("-"), words[4..].join(", ")), "abc.onion", "age1pq1x"));
        assert!(!matches(&words[..7].join("-"), "abc.onion", "age1pq1x"));
        assert!(!matches(&real, "abd.onion", "age1pq1x"));
    }
}
