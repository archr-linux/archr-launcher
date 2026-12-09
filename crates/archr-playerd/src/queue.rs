//! The play queue: order, repeat, shuffle (F041), reorder (F039), and the
//! items found missing on open. Pure; the daemon owns one.

use archr_player_proto::{Item, Repeat, MAX_QUEUE};

pub struct Queue {
    items: Vec<Item>,
    current: Option<usize>,
    /// Played in this shuffle cycle (also kept in order mode, so switching
    /// shuffle on mid-queue does not replay what was heard).
    played: Vec<bool>,
    missing: Vec<bool>,
    /// Shuffle order so far, for `back`; bounded by the queue length.
    history: Vec<usize>,
    rng: u64,
}

impl Queue {
    /// Truncates at MAX_QUEUE; `start` past the end means nothing current.
    pub fn new(mut items: Vec<Item>, start: usize, seed: u64) -> Self {
        items.truncate(MAX_QUEUE);
        let n = items.len();
        let mut q = Queue {
            items,
            current: None,
            played: vec![false; n],
            missing: vec![false; n],
            history: Vec::new(),
            rng: if seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                seed
            },
        };
        if start < n {
            q.set(start);
        }
        q
    }

    pub fn current(&self) -> Option<(usize, &Item)> {
        self.current.map(|i| (i, &self.items[i]))
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    fn set(&mut self, i: usize) {
        self.current = Some(i);
        self.played[i] = true;
    }

    fn playable(&self, i: usize) -> bool {
        !self.missing[i]
    }

    fn next_rand(&mut self) -> u64 {
        // xorshift64
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    /// The next item after an end of file (`by_user` false) or a Next press.
    /// None = the queue is over (the current item is left as it was).
    pub fn advance(&mut self, repeat: Repeat, shuffle: bool, by_user: bool) -> Option<usize> {
        let cur = self.current?;
        if repeat == Repeat::One && !by_user && self.playable(cur) {
            return Some(cur);
        }
        let wrap = repeat != Repeat::Off;
        let next = if shuffle {
            self.pick_unplayed(cur).or_else(|| {
                if !wrap {
                    return None;
                }
                self.played.iter_mut().for_each(|p| *p = false);
                self.history.clear();
                self.pick_unplayed(cur)
                    .or_else(|| self.playable(cur).then_some(cur))
            })
        } else {
            let n = self.items.len();
            let after = (cur + 1..n).find(|&i| self.playable(i));
            match after {
                Some(i) => Some(i),
                None if wrap => {
                    self.played.iter_mut().for_each(|p| *p = false);
                    (0..=cur).find(|&i| self.playable(i))
                }
                None => None,
            }
        }?;
        if shuffle {
            self.history.push(cur);
        }
        self.set(next);
        Some(next)
    }

    /// A random unplayed, playable item other than `cur`.
    fn pick_unplayed(&mut self, cur: usize) -> Option<usize> {
        let ok = |q: &Self, i: usize| i != cur && !q.played[i] && q.playable(i);
        let count = (0..self.items.len()).filter(|&i| ok(self, i)).count();
        if count == 0 {
            return None;
        }
        let k = (self.next_rand() % count as u64) as usize;
        (0..self.items.len()).filter(|&i| ok(self, i)).nth(k)
    }

    /// Prev: the item before (in shuffle, the one heard before). None at the start.
    pub fn back(&mut self, shuffle: bool) -> Option<usize> {
        let cur = self.current?;
        let prev = if shuffle {
            loop {
                match self.history.pop() {
                    Some(i) if self.playable(i) => break Some(i),
                    Some(_) => continue,
                    None => break None,
                }
            }
        } else {
            (0..cur).rev().find(|&i| self.playable(i))
        }?;
        self.set(prev);
        Some(prev)
    }

    pub fn jump(&mut self, index: usize) -> Option<usize> {
        if index >= self.items.len() || !self.playable(index) {
            return None;
        }
        if let Some(cur) = self.current {
            if cur != index && self.history.len() < self.items.len() {
                self.history.push(cur);
            }
        }
        self.set(index);
        Some(index)
    }

    /// Appends up to the queue limit; returns how many were taken.
    pub fn add(&mut self, items: Vec<Item>) -> usize {
        let take = items.len().min(MAX_QUEUE - self.items.len());
        self.items.extend(items.into_iter().take(take));
        let n = self.items.len();
        self.played.resize(n, false);
        self.missing.resize(n, false);
        take
    }

    /// F039 (Y). Removing the current item makes the one after it current
    /// (none when it was the last).
    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.items.len() {
            return false;
        }
        self.items.remove(index);
        self.played.remove(index);
        self.missing.remove(index);
        self.history.retain(|&i| i != index);
        self.history.iter_mut().for_each(|i| {
            if *i > index {
                *i -= 1
            }
        });
        self.current = match self.current {
            Some(c) if c > index => Some(c - 1),
            Some(c) if c == index && c < self.items.len() => Some(c),
            Some(c) if c == index => None,
            other => other,
        };
        true
    }

    /// F039 (L2/R2). The current item stays current wherever it moves.
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        let n = self.items.len();
        if from >= n || to >= n {
            return false;
        }
        let remap = |i: usize| {
            if i == from {
                to
            } else if from < i && i <= to {
                i - 1
            } else if to <= i && i < from {
                i + 1
            } else {
                i
            }
        };
        let item = self.items.remove(from);
        self.items.insert(to, item);
        let p = self.played.remove(from);
        self.played.insert(to, p);
        let m = self.missing.remove(from);
        self.missing.insert(to, m);
        self.current = self.current.map(remap);
        self.history.iter_mut().for_each(|i| *i = remap(*i));
        true
    }

    /// Skipped by advance, back and jump from now on.
    pub fn mark_missing(&mut self, index: usize) {
        if let Some(m) = self.missing.get_mut(index) {
            *m = true;
        }
    }
}
