//! Operational transformation for plain text.
//!
//! Text is indexed in Unicode scalar values (characters), never bytes, so an
//! operation produced on one machine applies unchanged on another. The model
//! follows the classic retain/insert/delete algebra: [`Op::diff`] turns two
//! texts into one operation, [`Op::apply`] replays it, and [`Op::transform`]
//! rebases two concurrent operations onto each other.

use serde::{Deserialize, Serialize};

use crate::error::{CollabError, Result};

/// One piece of an [`Op`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Comp {
    /// Keep `n` characters of the base text.
    #[serde(rename = "r")]
    Retain(usize),
    /// Insert this text at the current position.
    #[serde(rename = "i")]
    Insert(String),
    /// Drop `n` characters of the base text.
    #[serde(rename = "d")]
    Delete(usize),
}

/// A sequence of components describing an edit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Op {
    pub comps: Vec<Comp>,
}

fn clen(s: &str) -> usize {
    s.chars().count()
}

impl Op {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn retain(&mut self, n: usize) -> &mut Self {
        if n == 0 {
            return self;
        }
        if let Some(Comp::Retain(m)) = self.comps.last_mut() {
            *m = m.saturating_add(n);
        } else {
            self.comps.push(Comp::Retain(n));
        }
        self
    }

    pub fn insert(&mut self, s: &str) -> &mut Self {
        if s.is_empty() {
            return self;
        }
        match self.comps.as_mut_slice() {
            [.., Comp::Insert(t)] => t.push_str(s),
            [.., Comp::Insert(t), Comp::Delete(_)] => t.push_str(s),
            [.., Comp::Delete(_)] => {
                if let Some(d) = self.comps.pop() {
                    self.comps.push(Comp::Insert(s.to_string()));
                    self.comps.push(d);
                }
            }
            _ => self.comps.push(Comp::Insert(s.to_string())),
        }
        self
    }

    pub fn delete(&mut self, n: usize) -> &mut Self {
        if n == 0 {
            return self;
        }
        if let Some(Comp::Delete(m)) = self.comps.last_mut() {
            *m = m.saturating_add(n);
        } else {
            self.comps.push(Comp::Delete(n));
        }
        self
    }

    /// Number of characters this operation consumes from the base text.
    pub fn base_len(&self) -> usize {
        self.comps.iter().fold(0usize, |total, comp| match comp {
            Comp::Retain(n) | Comp::Delete(n) => total.saturating_add(*n),
            Comp::Insert(_) => total,
        })
    }

    /// Number of characters the text has after this operation is applied.
    pub fn target_len(&self) -> usize {
        self.comps.iter().fold(0usize, |total, comp| match comp {
            Comp::Retain(n) => total.saturating_add(*n),
            Comp::Insert(s) => total.saturating_add(clen(s)),
            Comp::Delete(_) => total,
        })
    }

    /// A cheap size estimate used for rate limiting: inserted bytes plus the
    /// number of deleted characters.
    pub fn changed_bytes(&self) -> usize {
        self.comps.iter().fold(0usize, |total, comp| match comp {
            Comp::Retain(_) => total,
            Comp::Insert(s) => total.saturating_add(s.len()),
            Comp::Delete(n) => total.saturating_add(*n),
        })
    }

    /// True when the operation changes nothing (only retained text).
    pub fn is_noop(&self) -> bool {
        self.comps
            .iter()
            .all(|comp| matches!(comp, Comp::Retain(_)))
    }

    /// Replay this operation on `text`.
    pub fn apply(&self, text: &str) -> Result<String> {
        let available = clen(text);
        let expected = self.base_len();
        if available != expected {
            return Err(CollabError::ot(format!(
                "the edit was made for {expected} characters, the text has {available}"
            )));
        }
        let mut out = String::with_capacity(text.len());
        let mut chars = text.chars();
        for comp in &self.comps {
            match comp {
                Comp::Retain(n) => {
                    out.extend(chars.by_ref().take(*n));
                }
                Comp::Insert(s) => out.push_str(s),
                Comp::Delete(n) => {
                    for _ in 0..*n {
                        chars.next();
                    }
                }
            }
        }
        Ok(out)
    }

    /// Build the smallest operation that turns `old` into `new`.
    ///
    /// Only the common prefix and suffix are trimmed; the changed middle is one
    /// replace. That keeps the operation simple and always correct.
    pub fn diff(old: &str, new: &str) -> Op {
        let a: Vec<char> = old.chars().collect();
        let b: Vec<char> = new.chars().collect();
        let pre = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let max_suffix = a.len().min(b.len()).saturating_sub(pre);
        let suffix = a
            .iter()
            .rev()
            .zip(b.iter().rev())
            .take(max_suffix)
            .take_while(|(x, y)| x == y)
            .count();
        let mut op = Op::new();
        op.retain(pre);
        let inserted: String = b[pre..b.len().saturating_sub(suffix)].iter().collect();
        op.insert(&inserted);
        op.delete(a.len().saturating_sub(suffix).saturating_sub(pre));
        op.retain(suffix);
        op
    }

    /// Compose two operations: `self` followed by `other`.
    pub fn compose(&self, other: &Op) -> Result<Op> {
        if self.target_len() != other.base_len() {
            return Err(CollabError::ot("compose: lengths differ"));
        }
        let mut out = Op::new();
        let mut a = self.comps.iter().cloned();
        let mut b = other.comps.iter().cloned();
        let (mut x, mut y) = (a.next(), b.next());
        loop {
            match (x.take(), y.take()) {
                (None, None) => break,
                (Some(Comp::Delete(n)), yy) => {
                    out.delete(n);
                    x = a.next();
                    y = yy;
                }
                (xx, Some(Comp::Insert(s))) => {
                    out.insert(&s);
                    x = xx;
                    y = b.next();
                }
                (None, _) | (_, None) => {
                    return Err(CollabError::ot(
                        "compose: operations end at different places",
                    ));
                }
                (Some(Comp::Retain(n)), Some(Comp::Retain(m))) => {
                    let k = n.min(m);
                    out.retain(k);
                    x = if n > k {
                        Some(Comp::Retain(n - k))
                    } else {
                        a.next()
                    };
                    y = if m > k {
                        Some(Comp::Retain(m - k))
                    } else {
                        b.next()
                    };
                }
                (Some(Comp::Insert(s)), Some(Comp::Delete(m))) => {
                    let n = clen(&s);
                    let k = n.min(m);
                    x = if n > k {
                        Some(Comp::Insert(s.chars().skip(k).collect()))
                    } else {
                        a.next()
                    };
                    y = if m > k {
                        Some(Comp::Delete(m - k))
                    } else {
                        b.next()
                    };
                }
                (Some(Comp::Insert(s)), Some(Comp::Retain(m))) => {
                    let n = clen(&s);
                    let k = n.min(m);
                    out.insert(&s.chars().take(k).collect::<String>());
                    x = if n > k {
                        Some(Comp::Insert(s.chars().skip(k).collect()))
                    } else {
                        a.next()
                    };
                    y = if m > k {
                        Some(Comp::Retain(m - k))
                    } else {
                        b.next()
                    };
                }
                (Some(Comp::Retain(n)), Some(Comp::Delete(m))) => {
                    let k = n.min(m);
                    out.delete(k);
                    x = if n > k {
                        Some(Comp::Retain(n - k))
                    } else {
                        a.next()
                    };
                    y = if m > k {
                        Some(Comp::Delete(m - k))
                    } else {
                        b.next()
                    };
                }
            }
        }
        Ok(out)
    }

    /// Rebase two concurrent operations made against the same text.
    ///
    /// `a1` and `b1` apply to the result of `b` and `a` respectively. When both
    /// operations insert at the same index, `a` wins (its insertion stays in
    /// front), which is the documented priority rule.
    pub fn transform(a: &Op, b: &Op) -> Result<(Op, Op)> {
        if a.base_len() != b.base_len() {
            return Err(CollabError::ot(
                "transform: the edits were made on different texts",
            ));
        }
        let (mut a1, mut b1) = (Op::new(), Op::new());
        let mut ia = a.comps.iter().cloned();
        let mut ib = b.comps.iter().cloned();
        let (mut x, mut y) = (ia.next(), ib.next());
        loop {
            match (x.take(), y.take()) {
                (None, None) => break,
                (Some(Comp::Insert(s)), yy) => {
                    a1.insert(&s);
                    b1.retain(clen(&s));
                    x = ia.next();
                    y = yy;
                }
                (xx, Some(Comp::Insert(s))) => {
                    a1.retain(clen(&s));
                    b1.insert(&s);
                    x = xx;
                    y = ib.next();
                }
                (None, _) | (_, None) => {
                    return Err(CollabError::ot(
                        "transform: operations end at different places",
                    ));
                }
                (Some(Comp::Retain(n)), Some(Comp::Retain(m))) => {
                    let k = n.min(m);
                    a1.retain(k);
                    b1.retain(k);
                    x = if n > k {
                        Some(Comp::Retain(n - k))
                    } else {
                        ia.next()
                    };
                    y = if m > k {
                        Some(Comp::Retain(m - k))
                    } else {
                        ib.next()
                    };
                }
                (Some(Comp::Delete(n)), Some(Comp::Delete(m))) => {
                    let k = n.min(m);
                    x = if n > k {
                        Some(Comp::Delete(n - k))
                    } else {
                        ia.next()
                    };
                    y = if m > k {
                        Some(Comp::Delete(m - k))
                    } else {
                        ib.next()
                    };
                }
                (Some(Comp::Delete(n)), Some(Comp::Retain(m))) => {
                    let k = n.min(m);
                    a1.delete(k);
                    x = if n > k {
                        Some(Comp::Delete(n - k))
                    } else {
                        ia.next()
                    };
                    y = if m > k {
                        Some(Comp::Retain(m - k))
                    } else {
                        ib.next()
                    };
                }
                (Some(Comp::Retain(n)), Some(Comp::Delete(m))) => {
                    let k = n.min(m);
                    b1.delete(k);
                    x = if n > k {
                        Some(Comp::Retain(n - k))
                    } else {
                        ia.next()
                    };
                    y = if m > k {
                        Some(Comp::Delete(m - k))
                    } else {
                        ib.next()
                    };
                }
            }
        }
        Ok((a1, b1))
    }

    /// Move a cursor position through this operation.
    ///
    /// Insertions before the cursor shift it right, deletions before it shift
    /// it left, and a cursor inside a deletion collapses to the deletion point.
    pub fn transform_index(&self, index: usize) -> usize {
        let (mut pos, mut out) = (0usize, index);
        for comp in &self.comps {
            if pos > index {
                break;
            }
            match comp {
                Comp::Retain(n) => pos = pos.saturating_add(*n),
                Comp::Insert(s) => out = out.saturating_add(clen(s)),
                Comp::Delete(n) => {
                    out = out.saturating_sub((*n).min(index.saturating_sub(pos)));
                    pos = pos.saturating_add(*n);
                }
            }
        }
        out
    }

    /// The distinct changed regions as `(start, deleted_chars, inserted_text)`.
    ///
    /// Positions refer to the base text, which is what an editor needs to
    /// rewrite a document in place.
    pub fn spans(&self) -> Vec<(usize, usize, String)> {
        let mut out: Vec<(usize, usize, String)> = Vec::new();
        let mut pos = 0usize;
        for comp in &self.comps {
            match comp {
                Comp::Retain(n) => pos = pos.saturating_add(*n),
                Comp::Insert(s) => match out.last_mut() {
                    Some(last) if last.0.saturating_add(last.1) == pos => last.2.push_str(s),
                    _ => out.push((pos, 0, s.clone())),
                },
                Comp::Delete(n) => {
                    match out.last_mut() {
                        Some(last) if last.0.saturating_add(last.1) == pos => {
                            last.1 = last.1.saturating_add(*n);
                        }
                        _ => out.push((pos, *n, String::new())),
                    }
                    pos = pos.saturating_add(*n);
                }
            }
        }
        out
    }

    /// Build the inverse operation, so `invert(op, base).apply(op.apply(base)?)? == base`.
    pub fn invert(&self, base: &str) -> Result<Op> {
        let chars: Vec<char> = base.chars().collect();
        if chars.len() != self.base_len() {
            return Err(CollabError::ot(format!(
                "invert: the edit was made for {} characters, the text has {}",
                self.base_len(),
                chars.len()
            )));
        }
        let mut inverse = Op::new();
        let mut pos = 0usize;
        for comp in &self.comps {
            match comp {
                Comp::Retain(n) => {
                    inverse.retain(*n);
                    pos = pos.saturating_add(*n);
                }
                Comp::Insert(s) => {
                    inverse.delete(clen(s));
                }
                Comp::Delete(n) => {
                    let end = pos.saturating_add(*n);
                    if end > chars.len() {
                        return Err(CollabError::ot(
                            "invert: the edit deletes past the end of the text",
                        ));
                    }
                    let deleted: String = chars[pos..end].iter().collect();
                    inverse.insert(&deleted);
                    pos = end;
                }
            }
        }
        if pos != chars.len() {
            return Err(CollabError::ot(
                "invert: the edit does not cover the whole text",
            ));
        }
        Ok(inverse)
    }
}

/// Invert an operation against the text it was made for.
pub fn invert(op: &Op, base: &str) -> Result<Op> {
    op.invert(base)
}

/// Client-side half of the OT protocol.
///
/// Keeps the operations the host has not acknowledged yet and rebases remote
/// operations on top of them so the local text stays consistent.
#[derive(Clone, Debug, Default)]
pub enum Client {
    #[default]
    Synced,
    Waiting(Op),
    WaitingBuffer(Op, Op),
}

impl Client {
    pub fn local(&mut self, op: Op) -> Result<Option<Op>> {
        match std::mem::take(self) {
            Client::Synced => {
                *self = Client::Waiting(op.clone());
                Ok(Some(op))
            }
            Client::Waiting(waiting) => {
                *self = Client::WaitingBuffer(waiting, op);
                Ok(None)
            }
            Client::WaitingBuffer(waiting, buffered) => {
                *self = Client::WaitingBuffer(waiting, buffered.compose(&op)?);
                Ok(None)
            }
        }
    }

    pub fn remote(&mut self, op: Op) -> Result<Op> {
        match std::mem::take(self) {
            Client::Synced => Ok(op),
            Client::Waiting(waiting) => {
                let (waiting, transformed) = Op::transform(&waiting, &op)?;
                *self = Client::Waiting(waiting);
                Ok(transformed)
            }
            Client::WaitingBuffer(waiting, buffered) => {
                let (waiting, first) = Op::transform(&waiting, &op)?;
                let (buffered, second) = Op::transform(&buffered, &first)?;
                *self = Client::WaitingBuffer(waiting, buffered);
                Ok(second)
            }
        }
    }

    /// Acknowledge the oldest in-flight local operation. Returns the next
    /// operation to send, if one was buffered while waiting.
    pub fn ack(&mut self) -> Option<Op> {
        match std::mem::take(self) {
            Client::Synced | Client::Waiting(_) => None,
            Client::WaitingBuffer(_, buffered) => {
                *self = Client::Waiting(buffered.clone());
                Some(buffered)
            }
        }
    }

    /// True when no local operation is waiting for an acknowledgement.
    pub fn is_synced(&self) -> bool {
        matches!(self, Client::Synced)
    }
}

/// Host-side text and revision history.
#[derive(Clone, Debug, Default)]
pub struct Server {
    pub text: String,
    pub rev: u64,
    pub history: std::collections::VecDeque<Op>,
}

const HISTORY: usize = 4000;

impl Server {
    pub fn new(text: String) -> Self {
        Self {
            text,
            rev: 0,
            history: Default::default(),
        }
    }

    /// Accept an operation made against revision `base`, rebasing it over any
    /// intervening history. Returns the operation as it applied to the current
    /// text.
    pub fn receive(&mut self, base: u64, op: Op) -> Result<Op> {
        let oldest = self.rev.saturating_sub(self.history.len() as u64);
        if base < oldest || base > self.rev {
            return Err(CollabError::ot("out of sync"));
        }
        let mut op = op;
        let skip = (base - oldest) as usize;
        for past in self.history.iter().skip(skip) {
            op = Op::transform(past, &op)?.1;
        }
        self.text = op.apply(&self.text)?;
        self.push(op.clone());
        Ok(op)
    }

    /// Apply a local operation (the host edited its own text).
    pub fn local(&mut self, op: Op) -> Result<()> {
        self.text = op.apply(&self.text)?;
        self.push(op);
        Ok(())
    }

    fn push(&mut self, op: Op) {
        self.rev = self.rev.saturating_add(1);
        self.history.push_back(op);
        while self.history.len() > HISTORY {
            self.history.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Client, Comp, Op, Server};
    use std::panic::{AssertUnwindSafe, catch_unwind};

    fn op(base: &str, new: &str) -> Op {
        Op::diff(base, new)
    }

    /// A tiny deterministic generator; property tests must not need a network
    /// or a random-number crate.
    struct Rng(u64);

    impl Rng {
        fn new(seed: u64) -> Self {
            Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
        }

        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, n: usize) -> usize {
            if n == 0 {
                0
            } else {
                (self.next() % n as u64) as usize
            }
        }

        fn text(&mut self, max: usize) -> String {
            const ALPHABET: &[char] = &[
                'a', 'b', 'c', 'x', 'y', 'z', ' ', '\n', 'é', 'ß', '中', '😀', '\t', '.', '/',
            ];
            let len = self.below(max + 1);
            (0..len)
                .map(|_| ALPHABET[self.below(ALPHABET.len())])
                .collect()
        }
    }

    #[test]
    fn diff_and_apply_round_trip() {
        for (a, b) in [
            ("", "abc"),
            ("abc", ""),
            ("hello world", "hello brave world"),
            ("héllo 😀 x", "héllo 🙂 xy"),
            ("same", "same"),
        ] {
            let edit = op(a, b);
            assert_eq!(edit.apply(a).unwrap(), b, "{a:?} -> {b:?}");
            assert_eq!(edit.base_len(), a.chars().count());
            assert_eq!(edit.target_len(), b.chars().count());
        }
        assert!(op("same", "same").is_noop());
    }

    #[test]
    fn transform_converges() {
        let base = "the quick brown fox";
        let cases = [
            ("the quick brown fox!", "The quick brown fox"),
            ("the brown fox", "the quick red fox"),
            ("the quick brown fox", "x"),
            ("ab the quick brown fox", "cd the quick brown fox"),
        ];
        for (x, y) in cases {
            let (a, b) = (op(base, x), op(base, y));
            let (a1, b1) = Op::transform(&a, &b).unwrap();
            let left = b1.apply(&a.apply(base).unwrap()).unwrap();
            let right = a1.apply(&b.apply(base).unwrap()).unwrap();
            assert_eq!(left, right, "{x:?} vs {y:?}");
        }
    }

    #[test]
    fn compose_is_one_then_the_other() {
        let a = op("abc", "abXc");
        let b = op("abXc", "aYbXc!");
        assert_eq!(a.compose(&b).unwrap().apply("abc").unwrap(), "aYbXc!");
    }

    #[test]
    fn caret_moves_with_the_edit() {
        let edit = op("hello world", "hello, big world");
        assert_eq!(edit.transform_index(0), 0);
        assert_eq!(edit.transform_index(6), 11);
        assert_eq!(op("abcdef", "af").transform_index(4), 1);
    }

    #[test]
    fn insert_wins_at_the_same_position() {
        let mut a = Op::new();
        a.retain(1).insert("A").retain(1);
        let mut b = Op::new();
        b.retain(1).insert("B").retain(1);
        let (a1, b1) = Op::transform(&a, &b).unwrap();
        assert_eq!(a1.apply(&b.apply("xy").unwrap()).unwrap(), "xABy");
        assert_eq!(b1.apply(&a.apply("xy").unwrap()).unwrap(), "xABy");
    }

    #[test]
    fn invert_undoes_the_edit() {
        for (a, b) in [
            ("", "abc"),
            ("abc", ""),
            ("hello world", "hello brave world"),
            ("héllo 😀 x", "héllo 🙂 xy"),
        ] {
            let edit = op(a, b);
            let inverse = edit.invert(a).unwrap();
            let changed = edit.apply(a).unwrap();
            assert_eq!(inverse.apply(&changed).unwrap(), a);
        }
    }

    #[test]
    fn host_and_two_guests_end_with_the_same_text() {
        let start = "fn main() {\n}\n".to_string();
        let mut host = Server::new(start.clone());
        let (mut g1, mut g2) = (Client::default(), Client::default());
        let (mut t1, mut t2) = (start.clone(), start.clone());
        let e1 = op(&t1, "fn main() {\n    run();\n}\n");
        t1 = e1.apply(&t1).unwrap();
        let s1 = g1.local(e1).unwrap().unwrap();
        let e2 = op(&t2, "fn start() {\n}\n");
        t2 = e2.apply(&t2).unwrap();
        let s2 = g2.local(e2).unwrap().unwrap();
        let e3 = op(&t2, "fn start() {\n}\n// done\n");
        t2 = e3.apply(&t2).unwrap();
        assert!(g2.local(e3).unwrap().is_none());
        let a1 = host.receive(0, s1).unwrap();
        let a2 = host.receive(0, s2).unwrap();
        assert!(g1.ack().is_none());
        t1 = g1.remote(a2).unwrap().apply(&t1).unwrap();
        t2 = g2.remote(a1).unwrap().apply(&t2).unwrap();
        let buffered = g2.ack().unwrap();
        let a3 = host.receive(2, buffered).unwrap();
        assert!(g2.ack().is_none());
        t1 = g1.remote(a3).unwrap().apply(&t1).unwrap();
        assert_eq!(t1, host.text);
        assert_eq!(t2, host.text);
        assert_eq!(host.text, "fn start() {\n    run();\n}\n// done\n");
    }

    #[test]
    fn spans_list_each_change_once() {
        let edit = op("abcdef", "aXcdeY");
        assert_eq!(edit.spans(), vec![(1, 5, "XcdeY".to_string())]);
        let mut edit2 = Op::new();
        edit2
            .retain(1)
            .insert("X")
            .delete(1)
            .retain(2)
            .delete(1)
            .insert("Y")
            .retain(1);
        assert_eq!(edit2.apply("abcdef").unwrap(), "aXcdYf");
        assert_eq!(
            edit2.spans(),
            vec![(1, 1, "X".to_string()), (4, 1, "Y".to_string())]
        );
    }

    #[test]
    fn property_diff_apply_round_trips() {
        let mut rng = Rng::new(1);
        for _ in 0..500 {
            let old = rng.text(48);
            let new = rng.text(48);
            let edit = Op::diff(&old, &new);
            assert_eq!(edit.base_len(), old.chars().count());
            assert_eq!(edit.apply(&old).unwrap(), new, "{old:?} -> {new:?}");
        }
    }

    #[test]
    fn property_transform_converges() {
        let mut rng = Rng::new(2);
        for _ in 0..500 {
            let base = rng.text(32);
            let left = rng.text(32);
            let right = rng.text(32);
            let a = Op::diff(&base, &left);
            let b = Op::diff(&base, &right);
            let (a1, b1) = Op::transform(&a, &b).unwrap();
            let l = b1.apply(&a.apply(&base).unwrap()).unwrap();
            let r = a1.apply(&b.apply(&base).unwrap()).unwrap();
            assert_eq!(l, r, "base {base:?}, left {left:?}, right {right:?}");
        }
    }

    #[test]
    fn property_compose_matches_sequential_edits() {
        let mut rng = Rng::new(3);
        for _ in 0..500 {
            let a = rng.text(24);
            let b = rng.text(24);
            let c = rng.text(24);
            let first = Op::diff(&a, &b);
            let second = Op::diff(&b, &c);
            let composed = first.compose(&second).unwrap();
            assert_eq!(composed.apply(&a).unwrap(), c, "{a:?} -> {b:?} -> {c:?}");
        }
    }

    #[test]
    fn property_invert_restores_the_base() {
        let mut rng = Rng::new(4);
        for _ in 0..500 {
            let old = rng.text(32);
            let new = rng.text(32);
            let edit = Op::diff(&old, &new);
            let changed = edit.apply(&old).unwrap();
            let inverse = edit.invert(&old).unwrap();
            assert_eq!(inverse.apply(&changed).unwrap(), old);
        }
    }

    #[test]
    fn property_cursor_stays_inside_the_target_text() {
        let mut rng = Rng::new(5);
        for _ in 0..500 {
            let old = rng.text(24);
            let new = rng.text(24);
            let edit = Op::diff(&old, &new);
            let target = edit.target_len();
            for index in 0..=old.chars().count() {
                assert!(edit.transform_index(index) <= target);
            }
        }
    }

    #[test]
    fn malformed_operations_error_instead_of_panicking() {
        let weird = [
            Op {
                comps: vec![Comp::Retain(usize::MAX)],
            },
            Op {
                comps: vec![Comp::Delete(usize::MAX)],
            },
            Op {
                comps: vec![Comp::Insert("x".into()), Comp::Retain(usize::MAX)],
            },
            Op {
                comps: vec![Comp::Retain(2), Comp::Delete(5)],
            },
            Op {
                comps: vec![Comp::Delete(1), Comp::Retain(1)],
            },
        ];
        for op in &weird {
            let result = catch_unwind(AssertUnwindSafe(|| {
                let _ = op.apply("abc");
                let _ = op.apply("");
                let _ = op.invert("abc");
                let _ = op.spans();
                let _ = op.transform_index(1);
                let _ = op.transform_index(usize::MAX);
                let _ = op.base_len();
                let _ = op.target_len();
                let _ = op.changed_bytes();
                let _ = op.is_noop();
                let _ = Op::transform(op, op);
                let _ = op.compose(op);
                let _ = Op::transform(&Op::new(), op);
                let _ = op.compose(&Op::default());
            }));
            assert!(result.is_ok(), "malformed op panicked: {op:?}");
        }
    }

    #[test]
    fn operations_survive_json() {
        let edit = op("ab", "aXb");
        let back: Op = serde_json::from_str(&serde_json::to_string(&edit).unwrap()).unwrap();
        assert_eq!(back, edit);
        let json = serde_json::to_value(&edit).unwrap();
        assert_eq!(json["comps"][0]["r"], 1);
        assert_eq!(json["comps"][1]["i"], "X");
    }
}
