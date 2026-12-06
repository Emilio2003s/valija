//! The source's codename: 7 words (77 bits) from the BIP-39 Spanish list.
//!
//! It is the only thing the source keeps. Argon2id stretches it into the source's
//! reply key, and the mailbox token is derived from the public half of that key,
//! so the mailbox never sees the codename itself.

use argon2::{Algorithm, Argon2, Params, Version};
use rand::Rng;
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

use crate::crypto::{MailboxIdentity, Recipient};
use crate::{Error, Result};

pub const WORDS: usize = 7;
const SALT: &[u8] = b"valija/codename/v1";

fn list() -> &'static [&'static str; 2048] {
    bip39::Language::Spanish.word_list()
}

/// Lowercase and without accents on vowels, so "ÁBACO" and "abaco" are the same word.
pub fn fold(word: &str) -> String {
    word.trim()
        .nfc()
        .collect::<String>()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            c => c,
        })
        .collect()
}

/// Looser than [`fold`]: any accent or diacritic goes, ñ included, whatever the Unicode
/// form (NFC or NFD). Used to recognise what people type: "bano" finds "baño".
pub fn loose(word: &str) -> String {
    word.trim().nfd().filter(|&c| !unicode_normalization::char::is_combining_mark(c)).collect::<String>().to_lowercase()
}

/// Splits what someone typed into words, at spaces, dashes, commas or middle dots.
pub fn split_words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| c.is_whitespace() || matches!(c, '-' | ',' | '·')).filter(|w| !w.is_empty())
}

pub fn word_index(word: &str) -> Option<usize> {
    let w = loose(word);
    list().iter().position(|x| loose(x) == w)
}

/// Picks `n` random words from the list (shown with their accents, in NFC form).
pub fn random_words(n: usize) -> Vec<String> {
    let mut rng = rand::rngs::OsRng;
    (0..n).map(|_| list()[rng.gen_range(0..2048)].nfc().collect()).collect()
}

/// A new random codename.
pub fn generate() -> String {
    random_words(WORDS).join(" ")
}

/// Canonical form: each word looked up in the list, then written as the list's word
/// [`fold`]ed, separated by one space. However it was typed ("bano", "BAÑO", NFD), a word
/// always gives the same canonical form, and so the same keys. Errors if a word is unknown.
pub fn normalize(codename: &str) -> Result<String> {
    let idx: Vec<Option<usize>> = split_words(codename).map(word_index).collect();
    if idx.len() != WORDS || idx.iter().any(|i| i.is_none()) {
        return Err(Error::Codename(WORDS));
    }
    Ok(idx.iter().map(|i| fold(list()[i.unwrap()])).collect::<Vec<_>>().join(" "))
}

/// What a codename unlocks: the key replies are encrypted to, and the mailbox token.
pub struct Derived {
    pub identity: MailboxIdentity,
    pub recipient: Recipient,
    pub token: String,
}

pub fn derive(codename: &str) -> Result<Derived> {
    let canon = Zeroizing::new(normalize(codename)?);
    let params = Params::new(64 * 1024, 3, 1, Some(32)).map_err(|_| Error::Key("argon2"))?;
    let mut seed = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(canon.as_bytes(), SALT, seed.as_mut())
        .map_err(|_| Error::Key("argon2"))?;
    let identity = MailboxIdentity::from_seed(&seed)?;
    let recipient = identity.recipient();
    let token = token_for(&recipient);
    Ok(Derived { identity, recipient, token })
}

/// The mailbox token for a reply key: public, and reveals nothing about the codename.
pub fn token_for(r: &Recipient) -> String {
    let mut h = Sha256::new();
    h.update(b"valija/token/v1\n");
    h.update(r.to_string().as_bytes());
    hex::encode(&h.finalize()[..16])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folded_list_has_no_collisions() {
        let mut seen = std::collections::HashSet::new();
        for w in list() {
            assert!(seen.insert(fold(w)), "duplicate after folding: {w}");
        }
    }

    #[test]
    fn loosely_folded_list_has_no_collisions() {
        let mut seen = std::collections::HashSet::new();
        for w in list() {
            assert!(seen.insert(loose(w)), "duplicate after folding: {w}");
        }
    }

    #[test]
    fn typed_without_accents_or_enie_gives_the_same_keys() {
        // The BIP-39 list is stored in NFD form.
        let with: Vec<String> = list().iter().map(|w| w.nfc().collect::<String>()).filter(|w| w.contains('ñ')).take(2).collect();
        assert_eq!(with.len(), 2);
        let phrase = format!("{} {} ábaco móvil ábaco ábaco ábaco", with[0], with[1]);
        let typed = format!("{}, {} - abaco movil abaco abaco abaco", loose(&with[0]), loose(&with[1]).to_uppercase());
        let nfd: String = phrase.nfd().collect();
        let canon = normalize(&phrase).unwrap();
        assert_eq!(normalize(&typed).unwrap(), canon);
        assert_eq!(normalize(&nfd).unwrap(), canon);
        // The canonical form keeps the ñ, as before: codenames already given still work.
        assert!(canon.contains('ñ'));
        assert_eq!(derive(&typed).unwrap().token, derive(&phrase).unwrap().token);
    }

    #[test]
    fn generate_and_derive() {
        let c = generate();
        assert_eq!(c.split(' ').count(), WORDS);
        let a = derive(&c).unwrap();
        // Same words typed differently: upper case, no accents, extra spaces, dashes.
        let typed = fold(&c).to_uppercase().replace(' ', "  -  ");
        let b = derive(&typed).unwrap();
        assert_eq!(a.recipient.to_string(), b.recipient.to_string());
        assert_eq!(a.token, b.token);
        assert_eq!(a.token.len(), 32);
        assert!(!a.token.contains(&fold(c.split(' ').next().unwrap())));
    }

    #[test]
    fn different_codenames_different_keys() {
        let a = derive(&generate()).unwrap();
        let b = derive(&generate()).unwrap();
        assert_ne!(a.token, b.token);
        assert_ne!(a.recipient.to_string(), b.recipient.to_string());
    }

    #[test]
    fn wrong_codenames_are_refused() {
        assert!(derive("hola").is_err());
        assert!(derive("ábaco ábaco ábaco ábaco ábaco ábaco zzzz").is_err());
        assert!(derive("ábaco ábaco ábaco ábaco ábaco ábaco ábaco ábaco").is_err());
        assert!(derive("ábaco ábaco ábaco ábaco ábaco ábaco ábaco").is_ok());
    }
}
