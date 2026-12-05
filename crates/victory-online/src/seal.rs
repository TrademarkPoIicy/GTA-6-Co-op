//! Packets only holders of the session password can read or make.
//!
//! ```text
//! 0  'X'            4  the sender's run (random per start)
//! 1  version        8  the packet's number in that run
//! 2  kind          12  body, enciphered
//! 3  sender        ..  16 bytes: the tag over header and body
//! ```
//!
//! Two keys come from the password (BLAKE3's key derivation, each with its
//! own context). The body is XORed with a stream made from the first key and
//! the header, which never repeats: a sender numbers its packets and picks a
//! new random run at every start. The tag is the second key's keyed hash of
//! header and enciphered body. A receiver takes a packet only if the tag is
//! right and the number is new ([`Window`]), so a recorded packet sent again
//! is dropped.
//!
//! This keeps a private session private from people who do not have the
//! password. It is not meant to stand against a member of the session: all
//! of them hold the same password.

use crate::proto;

/// The header's length, and the tag's.
pub const HEADER: usize = 12;
pub const TAG: usize = 16;
/// The largest packet either end sends or takes.
pub const MAX_PACKET: usize = 1400;

const MAGIC: u8 = b'X';

/// The two keys of a session.
#[derive(Clone)]
pub struct Key {
    cipher: [u8; 32],
    tag: [u8; 32],
}

impl Key {
    /// The keys of the session with `password` (which may be empty: then
    /// anyone who can reach the server can join).
    pub fn from_password(password: &str) -> Key {
        Key {
            cipher: blake3::derive_key("xmem online 2026-12 v1 body cipher", password.as_bytes()),
            tag: blake3::derive_key("xmem online 2026-12 v1 packet tag", password.as_bytes()),
        }
    }
}

/// The clear part of a packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub kind: u8,
    pub sender: u8,
    pub run: u32,
    pub number: u32,
}

impl Header {
    fn bytes(&self) -> [u8; HEADER] {
        let mut b = [0u8; HEADER];
        b[0] = MAGIC;
        b[1] = proto::VERSION;
        b[2] = self.kind;
        b[3] = self.sender;
        b[4..8].copy_from_slice(&self.run.to_le_bytes());
        b[8..12].copy_from_slice(&self.number.to_le_bytes());
        b
    }
}

fn cipher(key: &Key, header: &[u8; HEADER], body: &mut [u8]) {
    let mut stream = blake3::Hasher::new_keyed(&key.cipher)
        .update(header)
        .finalize_xof();
    let mut pad = [0u8; 64];
    for chunk in body.chunks_mut(64) {
        stream.fill(&mut pad[..chunk.len()]);
        for (b, p) in chunk.iter_mut().zip(pad) {
            *b ^= p;
        }
    }
}

fn tag(key: &Key, header: &[u8; HEADER], body: &[u8]) -> [u8; TAG] {
    let hash = blake3::Hasher::new_keyed(&key.tag)
        .update(header)
        .update(body)
        .finalize();
    let mut out = [0u8; TAG];
    out.copy_from_slice(&hash.as_bytes()[..TAG]);
    out
}

/// The packet for `body` under `header`.
pub fn seal(key: &Key, header: Header, body: &[u8]) -> Vec<u8> {
    let head = header.bytes();
    let mut packet = Vec::with_capacity(HEADER + body.len() + TAG);
    packet.extend(head);
    packet.extend(body);
    cipher(key, &head, &mut packet[HEADER..]);
    let t = tag(key, &head, &packet[HEADER..]);
    packet.extend(t);
    packet
}

/// The header and body of `packet`, if it was made with `key` and speaks
/// this version.
pub fn open(key: &Key, packet: &[u8]) -> Option<(Header, Vec<u8>)> {
    if packet.len() < HEADER + TAG || packet.len() > MAX_PACKET {
        return None;
    }
    let (head, rest) = packet.split_first_chunk::<HEADER>()?;
    let (body, given) = rest.split_at(rest.len() - TAG);
    if head[0] != MAGIC || head[1] != proto::VERSION {
        return None;
    }
    // Compared as hashes are: without stopping at the first difference.
    let expect = tag(key, head, body);
    let differ = expect
        .iter()
        .zip(given)
        .fold(0u8, |acc, (a, b)| acc | (a ^ b));
    if differ != 0 {
        return None;
    }
    let mut body = body.to_vec();
    cipher(key, head, &mut body);
    Some((
        Header {
            kind: head[2],
            sender: head[3],
            run: u32::from_le_bytes(head[4..8].try_into().expect("4 bytes")),
            number: u32::from_le_bytes(head[8..12].try_into().expect("4 bytes")),
        },
        body,
    ))
}

/// A run of this process: random, so that no header repeats across starts.
pub fn new_run() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    h.finish() as u32
}

/// Which packet numbers of one sender's run were taken: each only once, and
/// none older than 64 before the newest. (Whose run it is, is the owner's to
/// check: a packet of another run is not this window's.)
#[derive(Debug, Clone, Copy, Default)]
pub struct Window {
    newest: u32,
    seen: u64,
    any: bool,
}

impl Window {
    /// Whether the packet `number` is new; if so it is now taken.
    pub fn take(&mut self, number: u32) -> bool {
        if !self.any {
            *self = Window {
                newest: number,
                seen: 1,
                any: true,
            };
            return true;
        }
        if number > self.newest {
            let ahead = number - self.newest;
            self.seen = if ahead >= 64 { 0 } else { self.seen << ahead };
            self.seen |= 1;
            self.newest = number;
            return true;
        }
        let behind = self.newest - number;
        if behind >= 64 || self.seen & (1 << behind) != 0 {
            return false;
        }
        self.seen |= 1 << behind;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(number: u32) -> Header {
        Header {
            kind: 4,
            sender: 2,
            run: 0x1234_5678,
            number,
        }
    }

    #[test]
    fn a_packet_opens_with_its_password_only() {
        let key = Key::from_password("friends only");
        let body: Vec<u8> = (0..200u8).collect();
        let packet = seal(&key, header(9), &body);
        assert_eq!(packet.len(), HEADER + 200 + TAG);
        // The body does not travel in the clear.
        assert!(!packet.windows(16).any(|w| w == &body[..16]));
        assert_eq!(open(&key, &packet), Some((header(9), body)));
        assert_eq!(open(&Key::from_password("friends only "), &packet), None);
        assert_eq!(open(&Key::from_password(""), &packet), None);
    }

    #[test]
    fn a_changed_packet_does_not_open() {
        let key = Key::from_password("pw");
        let packet = seal(&key, header(1), b"where I am");
        for i in 0..packet.len() {
            let mut bad = packet.clone();
            bad[i] ^= 0x40;
            assert_eq!(open(&key, &bad), None, "byte {i}");
        }
        assert_eq!(open(&key, &packet[..packet.len() - 1]), None);
        assert_eq!(open(&key, &[]), None);
    }

    #[test]
    fn two_packets_never_share_a_stream() {
        let key = Key::from_password("pw");
        let a = seal(&key, header(1), &[0u8; 32]);
        let b = seal(&key, header(2), &[0u8; 32]);
        assert_ne!(a[HEADER..HEADER + 32], b[HEADER..HEADER + 32]);
        let other_run = seal(
            &key,
            Header {
                run: 1,
                ..header(1)
            },
            &[0u8; 32],
        );
        assert_ne!(a[HEADER..HEADER + 32], other_run[HEADER..HEADER + 32]);
    }

    #[test]
    fn a_number_is_taken_once() {
        let mut w = Window::default();
        assert!(w.take(10));
        assert!(!w.take(10));
        assert!(w.take(12));
        // Late, but new.
        assert!(w.take(11));
        assert!(!w.take(11));
        assert!(w.take(500));
        // Too old to tell.
        assert!(!w.take(12));
        assert!(!w.take(436));
        assert!(w.take(437));
        assert!(!w.take(437));
    }
}
