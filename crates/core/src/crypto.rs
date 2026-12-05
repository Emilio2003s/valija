//! Encryption with age, using its hybrid post-quantum recipients (ML-KEM-768 + X25519):
//! a recording of today's traffic stays private even against a future quantum computer.

use std::io::{Read, Write};
use std::iter;
use std::str::FromStr;

use age::secrecy::{ExposeSecret, SecretString};

use crate::{Error, Result};

const AGE_MAGIC: &[u8] = b"age-encryption.org/v1\n";

/// The public half: anyone can encrypt to it.
#[derive(Clone, Debug)]
pub struct Recipient(age::pq::Recipient);

impl Recipient {
    pub fn parse(s: &str) -> Result<Self> {
        age::pq::Recipient::from_str(s.trim()).map(Recipient).map_err(Error::Key)
    }
}

impl std::fmt::Display for Recipient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// The private half, held by the newsroom (or derived from a source's codename).
#[derive(Clone)]
pub struct MailboxIdentity(age::pq::Identity);

impl MailboxIdentity {
    pub fn generate() -> Self {
        Self(age::pq::Identity::generate())
    }

    /// Builds the identity from a 32-byte seed (used for codename-derived reply keys).
    pub fn from_seed(seed: &[u8; 32]) -> Result<Self> {
        let hrp = bech32::Hrp::parse("age-secret-key-pq-").map_err(|_| Error::Key("hrp"))?;
        let s = bech32::encode::<bech32::Bech32>(hrp, seed).map_err(|_| Error::Key("seed"))?;
        let s = SecretString::from(s.to_uppercase());
        age::pq::Identity::from_str(s.expose_secret()).map(Self).map_err(Error::Key)
    }

    pub fn parse(s: &str) -> Result<Self> {
        age::pq::Identity::from_str(s.trim()).map(Self).map_err(Error::Key)
    }

    pub fn to_secret_string(&self) -> SecretString {
        self.0.to_string()
    }

    pub fn recipient(&self) -> Recipient {
        Recipient(self.0.to_public())
    }
}

pub fn encrypt(plain: &[u8], to: &Recipient) -> Result<Vec<u8>> {
    let enc = age::Encryptor::with_recipients(iter::once(&to.0 as &dyn age::Recipient)).map_err(|_| Error::Key("recipient"))?;
    let mut out = Vec::with_capacity(plain.len() + 2048);
    let mut w = enc.wrap_output(&mut out)?;
    w.write_all(plain)?;
    w.finish()?;
    Ok(out)
}

pub fn decrypt(cipher: &[u8], with: &MailboxIdentity) -> Result<Vec<u8>> {
    let dec = age::Decryptor::new_buffered(cipher).map_err(|_| Error::Decrypt)?;
    let mut r = dec.decrypt(iter::once(&with.0 as &dyn age::Identity)).map_err(|_| Error::Decrypt)?;
    let mut out = vec![];
    r.read_to_end(&mut out).map_err(|_| Error::Decrypt)?;
    Ok(out)
}

/// Encrypts a secret (the newsroom key) with a passphrase, using age's scrypt recipient.
pub fn seal_with_passphrase(plain: &[u8], passphrase: &str) -> Result<Vec<u8>> {
    let enc = age::Encryptor::with_user_passphrase(SecretString::from(passphrase.to_owned()));
    let mut out = vec![];
    let mut w = enc.wrap_output(&mut out)?;
    w.write_all(plain)?;
    w.finish()?;
    Ok(out)
}

pub fn open_with_passphrase(cipher: &[u8], passphrase: &str) -> Result<Vec<u8>> {
    let dec = age::Decryptor::new_buffered(cipher).map_err(|_| Error::Passphrase)?;
    let id = age::scrypt::Identity::new(SecretString::from(passphrase.to_owned()));
    let mut r = dec.decrypt(iter::once(&id as &dyn age::Identity)).map_err(|_| Error::Passphrase)?;
    let mut out = vec![];
    r.read_to_end(&mut out).map_err(|_| Error::Passphrase)?;
    Ok(out)
}

const WIRE_MAGIC: &[u8; 10] = b"VALIJA-W1\n";
/// Room for the age header (it carries random-length "grease"), framing and the MAC tags.
pub const WIRE_OVERHEAD: usize = 64 * 1024;

/// Encrypts a padded package and frames it so the result is exactly
/// `plain.len() + WIRE_OVERHEAD` bytes: two packages in the same bucket are
/// indistinguishable by size, even though age headers vary in length.
pub fn seal(plain: &[u8], to: &Recipient) -> Result<Vec<u8>> {
    let c = encrypt(plain, to)?;
    let target = plain.len() + WIRE_OVERHEAD;
    let head = WIRE_MAGIC.len() + 8;
    if head + c.len() > target {
        return Err(Error::Invalid("ciphertext larger than its frame"));
    }
    let mut out = Vec::with_capacity(target);
    out.extend_from_slice(WIRE_MAGIC);
    out.extend_from_slice(&(c.len() as u64).to_be_bytes());
    out.extend_from_slice(&c);
    let mut pad = vec![0u8; target - out.len()];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut pad);
    out.extend_from_slice(&pad);
    Ok(out)
}

/// The ciphertext inside a frame, if the frame is well formed.
pub fn unframe(wire: &[u8]) -> Result<&[u8]> {
    let head = WIRE_MAGIC.len() + 8;
    if wire.len() < head || &wire[..WIRE_MAGIC.len()] != WIRE_MAGIC {
        return Err(Error::Invalid("not a Valija frame"));
    }
    let n = u64::from_be_bytes(wire[WIRE_MAGIC.len()..head].try_into().unwrap());
    let n = usize::try_from(n).map_err(|_| Error::Invalid("frame length"))?;
    let c = head.checked_add(n).and_then(|e| wire.get(head..e)).ok_or(Error::Invalid("frame length"))?;
    if !c.starts_with(AGE_MAGIC) {
        return Err(Error::Invalid("not encrypted"));
    }
    Ok(c)
}

pub fn open(wire: &[u8], with: &MailboxIdentity) -> Result<Vec<u8>> {
    decrypt(unframe(wire).map_err(|_| Error::Decrypt)?, with)
}

/// Cheap check used to refuse junk uploads: a well-formed frame of an allowed size.
pub fn looks_encrypted(wire: &[u8]) -> bool {
    wire.len() > WIRE_OVERHEAD
        && crate::pack::bucket(wire.len() - WIRE_OVERHEAD).ok() == Some(wire.len() - WIRE_OVERHEAD)
        && unframe(wire).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_wrong_key() {
        let a = MailboxIdentity::generate();
        let b = MailboxIdentity::generate();
        let c = encrypt(b"documento secreto", &a.recipient()).unwrap();
        assert!(!c.windows(9).any(|w| w == b"documento"));
        assert_eq!(decrypt(&c, &a).unwrap(), b"documento secreto");
        assert!(matches!(decrypt(&c, &b), Err(Error::Decrypt)));
    }

    #[test]
    fn tampering_is_detected() {
        let a = MailboxIdentity::generate();
        let mut c = encrypt(&vec![5u8; 100_000], &a.recipient()).unwrap();
        let n = c.len();
        c[n - 50] ^= 1;
        assert!(decrypt(&c, &a).is_err());
        c.truncate(n - 1000);
        assert!(decrypt(&c, &a).is_err());
    }

    #[test]
    fn frames_have_exact_sizes() {
        let a = MailboxIdentity::generate();
        let sizes: Vec<usize> = (0..8u8).map(|i| seal(&vec![i; 65536], &a.recipient()).unwrap().len()).collect();
        assert!(sizes.iter().all(|&n| n == 65536 + WIRE_OVERHEAD), "{sizes:?}");
        let w = seal(&vec![3u8; 65536], &a.recipient()).unwrap();
        assert!(looks_encrypted(&w));
        assert_eq!(open(&w, &a).unwrap(), vec![3u8; 65536]);
        assert!(!looks_encrypted(&w[..w.len() - 1]));
        assert!(!looks_encrypted(b"VALIJA-W1\n\xff\xff\xff\xff\xff\xff\xff\xff"));
        let mut bad = w.clone();
        bad[30] ^= 0xff;
        assert!(open(&bad, &a).is_err());
    }

    #[test]
    fn seeds_and_strings() {
        let s = [7u8; 32];
        let a = MailboxIdentity::from_seed(&s).unwrap();
        let b = MailboxIdentity::from_seed(&s).unwrap();
        assert_eq!(a.recipient().to_string(), b.recipient().to_string());
        assert!(a.recipient().to_string().starts_with("age1pq1"));
        let again = MailboxIdentity::parse(a.to_secret_string().expose_secret()).unwrap();
        assert_eq!(again.recipient().to_string(), a.recipient().to_string());
        assert_eq!(Recipient::parse(&a.recipient().to_string()).unwrap().to_string(), a.recipient().to_string());
    }

    #[test]
    fn passphrase() {
        let c = seal_with_passphrase(b"clave", "correcta caballo bateria").unwrap();
        assert_eq!(open_with_passphrase(&c, "correcta caballo bateria").unwrap(), b"clave");
        assert!(matches!(open_with_passphrase(&c, "otra"), Err(Error::Passphrase)));
    }
}
