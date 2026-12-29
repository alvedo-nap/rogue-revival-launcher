//! The signature on the files a launcher installs on a player's PC.
//!
//! It is made with a key only the server's owner has, and covers what the
//! file is, its name, its size and its hash: a copy of it next to another
//! file is worth nothing. The server never has the secret key: whoever takes
//! the server over cannot make the launchers install a file of theirs.

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

/// The key every signature is checked with.
pub const PUBLIC_KEY: [u8; 32] = [
    0xe7, 0xf0, 0x83, 0x1d, 0x47, 0x6d, 0x26, 0x4d, 0x39, 0x01, 0xb1, 0xd8, 0x17, 0x99, 0xf6, 0xd6,
    0x28, 0xc4, 0x4e, 0x83, 0x18, 0xc5, 0xde, 0x8c, 0xb8, 0x85, 0xf8, 0x45, 0x64, 0xfa, 0x8a, 0x23,
];

/// The [`File::kind`] of the content pak.
pub const CONTENT_PAK: &str = "content-pak";

/// The [`File::kind`] of the anti-cheat.
pub const ANTI_CHEAT: &str = "anti-cheat";

/// What a signature says of a file.
#[derive(Debug, Clone, Copy)]
pub struct File<'a> {
    /// What it is for: a signed pak must never pass for something else.
    pub kind: &'a str,
    pub name: &'a str,
    pub size: u64,
    /// Its SHA-256, in lowercase hexadecimal.
    pub sha256: &'a str,
}

impl File<'_> {
    /// The signed text. The name comes last, as the only part that could hold
    /// anything: the others cannot be moved into each other.
    fn statement(&self) -> Option<Vec<u8>> {
        let hash = self.sha256.len() == 64
            && self
                .sha256
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        let kind = !self.kind.is_empty() && self.kind.bytes().all(|b| b.is_ascii_graphic());
        (hash && kind).then(|| {
            format!(
                "Rogue Revival signed file 1\n{}\n{}\n{}\n{}",
                self.kind, self.size, self.sha256, self.name
            )
            .into_bytes()
        })
    }
}

/// The public key of `secret`.
pub fn public_key(secret: &[u8; 32]) -> [u8; 32] {
    SigningKey::from_bytes(secret).verifying_key().to_bytes()
}

/// The signature of `file`, in hexadecimal; none when its hash is not one.
pub fn sign(secret: &[u8; 32], file: &File) -> Option<String> {
    let signature = SigningKey::from_bytes(secret).sign(&file.statement()?);
    Some(to_hex(&signature.to_bytes()))
}

/// Whether `signature` is the one of `file` by the owner of `key`.
pub fn verify(key: &[u8; 32], file: &File, signature: &str) -> bool {
    let check = || {
        let signature = Signature::from_bytes(&from_hex(signature.trim())?);
        let key = VerifyingKey::from_bytes(key).ok()?;
        key.verify_strict(&file.statement()?, &signature).ok()
    };
    check().is_some()
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The `N` bytes `text` writes in hexadecimal.
pub fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let digits = text.as_bytes();
    if digits.len() != 2 * N {
        return None;
    }
    let digit = |b: u8| char::from(b).to_digit(16);
    let mut bytes = [0; N];
    for (byte, pair) in bytes.iter_mut().zip(digits.chunks_exact(2)) {
        *byte = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: [u8; 32] = [7; 32];
    const HASH: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    fn pak() -> File<'static> {
        File {
            kind: CONTENT_PAK,
            name: "RogueServer_9999_P.pak",
            size: 4,
            sha256: HASH,
        }
    }

    #[test]
    fn a_signature_is_good_for_its_file_only() {
        let key = public_key(&SECRET);
        let signature = sign(&SECRET, &pak()).unwrap();
        assert!(verify(&key, &pak(), &signature));
        assert!(verify(&key, &pak(), &format!("{signature}\r\n")));

        let other_hash = HASH.replace('9', "8");
        let others = [
            File {
                sha256: &other_hash,
                ..pak()
            },
            File { size: 5, ..pak() },
            File {
                name: "RogueServer_9999_P (1).pak",
                ..pak()
            },
            File {
                kind: "anti-cheat",
                ..pak()
            },
        ];
        for other in others {
            assert!(!verify(&key, &other, &signature), "{other:?}");
        }
    }

    #[test]
    fn nobody_else_can_sign() {
        let key = public_key(&SECRET);
        let theirs = sign(&[8; 32], &pak()).unwrap();
        assert!(!verify(&key, &pak(), &theirs));
        for junk in ["", "00", "zz", &"0".repeat(128), &"é".repeat(64)] {
            assert!(!verify(&key, &pak(), junk), "{junk}");
        }
    }

    #[test]
    fn a_bad_hash_is_never_signed() {
        for sha256 in ["", "9F86", &HASH.to_uppercase(), &"g".repeat(64)] {
            assert!(sign(&SECRET, &File { sha256, ..pak() }).is_none());
        }
    }

    #[test]
    fn hexadecimal_reads_back() {
        assert_eq!(from_hex(&to_hex(&SECRET)), Some(SECRET));
        assert_eq!(from_hex::<2>("0a1"), None);
        assert_eq!(from_hex::<2>("0a1g"), None);
    }
}
