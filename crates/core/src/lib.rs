//! Valija core: everything that happens to a submission before and after the network.
//!
//! * [`pack`] puts files and a message in one package and pads it to a fixed size,
//!   so the size on the wire only reveals a coarse bucket.
//! * [`crypto`] encrypts with age's hybrid post-quantum recipients (ML-KEM-768 + X25519).
//! * [`codename`] turns a 7-word phrase into the source's reply key and mailbox token.
//! * [`verify`] gives a mailbox a short code people can compare out loud.
//! * [`mailbox`] stores submissions encrypted at rest; accepting one needs no secret.
//! * [`prepare`] cleans files with Sin Rastro before they are packed.

pub mod codename;
pub mod crypto;
pub mod device;
pub mod mailbox;
pub mod pack;
pub mod prepare;
pub mod verify;

pub use crypto::{MailboxIdentity, Recipient};
pub use pack::{Package, PackedFile};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the package is too large ({0} bytes; the limit is {1})")]
    TooLarge(usize, usize),
    #[error("this is not a Valija package")]
    NotAPackage,
    #[error("the data could not be decrypted with this key, or it was altered")]
    Decrypt,
    #[error("wrong passphrase")]
    Passphrase,
    #[error("the codename must have {0} words from the list")]
    Codename(usize),
    #[error("invalid key: {0}")]
    Key(&'static str),
    #[error("invalid mailbox data: {0}")]
    Invalid(&'static str),
    #[error("the mailbox is full: it accepts nothing more until the newsroom saves and deletes what arrived")]
    Full,
    #[error("there is no mailbox at {0}")]
    NoMailbox(std::path::PathBuf),
    #[error("there is no submission with that id")]
    NoSubmission,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
