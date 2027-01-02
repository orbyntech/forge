//! Key events that belong together, as one piece of input.
//!
//! A terminal answers questions of a program, such as "where is the cursor",
//! with a sequence that starts with Escape. The Windows console hands it over
//! as single keys. Sent one by one, a program takes the first for the Escape
//! key and the rest for typed text (`vi` writes it into the file).

use std::time::Duration;

/// How long the rest of a sequence may take. A person who presses Escape
/// waits this long too.
const REST: Duration = Duration::from_millis(30);
/// The most that is sent at once, so that a large paste keeps moving.
const MOST: usize = 8 * 1024;

/// Whether `input` ends in the middle of an escape sequence.
fn unfinished(input: &[u8]) -> bool {
    let Some(at) = input.iter().rposition(|b| *b == 0x1b) else { return false };

    match &input[at + 1..] {
        [] => true,
        // CSI: up to a byte from `@` to `~`.
        [b'[', rest @ ..] => !rest.iter().any(|b| (0x40..=0x7e).contains(b)),
        // SS3: one more byte.
        [b'O'] => true,
        // DCS, OSC, PM and APC: up to BEL, or `ESC \\`, whose Escape is then
        // the last one.
        [b'P' | b']' | b'^' | b'_', rest @ ..] => !rest.contains(&0x07),
        _ => false,
    }
}

/// `first` and what comes with it. `next` waits up to a time for more; an
/// empty piece is an event that is no input, such as a key that was let go.
/// `None`: nothing came.
pub(super) fn gather(first: Vec<u8>, mut next: impl FnMut(Duration) -> Option<Vec<u8>>) -> Vec<u8> {
    let mut input = first;

    while input.len() < MOST {
        let wait = if unfinished(&input) { REST } else { Duration::ZERO };

        match next(wait) {
            Some(more) => input.extend(more),
            None => break,
        }
    }

    input
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Input that comes key by key; `None`: a pause longer than any wait.
    fn all(keys: &[Option<&[u8]>]) -> Vec<Vec<u8>> {
        let mut keys = keys.iter().copied().peekable();
        let mut out = Vec::new();

        while let Some(key) = keys.next() {
            let Some(first) = key else { continue };

            out.push(gather(first.to_vec(), |_| keys.next_if(|k| k.is_some()).flatten().map(<[u8]>::to_vec)));
        }

        out
    }

    #[test]
    fn a_reply_stays_in_one_piece() {
        let reply = b"\x1b[3;1R\x1b[>0;10;1c";
        let keys: Vec<Option<&[u8]>> = reply.chunks(1).map(Some).collect();
        assert_eq!(all(&keys), [reply.to_vec()]);
    }

    #[test]
    fn it_waits_only_in_the_middle_of_a_sequence() {
        for (input, waits) in [
            (&b"a"[..], false),
            (b"\x1b", true),
            (b"\x1b[", true),
            (b"\x1b[3;1", true),
            (b"\x1b[3;1R", false),
            (b"\x1b[3;1Rx", false),
            (b"\x1bO", true),
            (b"\x1bOP", false),
            (b"\x1bx", false),
            (b"\x1b]11;rgb:0000/0000", true),
            (b"\x1b]11;rgb:0000/0000\x07", false),
            (b"\x1b]11;rgb:0000/0000\x1b", true),
            (b"\x1b]11;rgb:0000/0000\x1b\\", false),
        ] {
            let mut waited = Vec::new();
            gather(input.to_vec(), |w| {
                waited.push(w);
                None
            });
            assert_eq!(waited, [if waits { REST } else { Duration::ZERO }], "{input:?}");
        }
    }

    #[test]
    fn a_key_that_is_let_go_does_not_end_a_reply() {
        assert_eq!(all(&[Some(b"\x1b"), Some(b""), Some(b"["), Some(b""), Some(b"A")]), [b"\x1b[A".to_vec()]);
    }

    #[test]
    fn escape_alone_goes_out_alone() {
        assert_eq!(
            all(&[Some(b"\x1b"), None, Some(b":"), None, Some(b"w")]),
            [b"\x1b".to_vec(), b":".into(), b"w".into()]
        );
    }

    #[test]
    fn a_large_paste_keeps_moving() {
        let sent = gather(vec![b'a'], |_| Some(vec![b'a'; 100]));
        assert!((MOST..MOST + 100).contains(&sent.len()));
    }
}
