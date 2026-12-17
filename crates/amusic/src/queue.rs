//! Play queue with shuffle and repeat.

use rand::seq::SliceRandom;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    pub fn cycle(self) -> Self {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Repeat::Off => "",
            Repeat::All => "repeat",
            Repeat::One => "repeat one",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Queue<T> {
    items: Vec<T>,
    /// Play order as indices into `items`.
    order: Vec<usize>,
    /// Position in `order`.
    cursor: Option<usize>,
    pub shuffle: bool,
    pub repeat: Repeat,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            order: Vec::new(),
            cursor: None,
            shuffle: false,
            repeat: Repeat::Off,
        }
    }
}

impl<T: Clone> Queue<T> {
    /// Replace the queue; playback starts at `start`.
    pub fn set(&mut self, items: Vec<T>, start: usize) {
        self.items = items;
        if self.items.is_empty() {
            self.order.clear();
            self.cursor = None;
            return;
        }
        let start = start.min(self.items.len() - 1);
        self.order = (0..self.items.len()).collect();
        if self.shuffle {
            self.shuffle_after(start);
            self.cursor = Some(0);
        } else {
            self.cursor = Some(start);
        }
    }

    /// Put `first` at the front and shuffle the rest.
    fn shuffle_after(&mut self, first: usize) {
        let mut rest: Vec<usize> = (0..self.items.len()).filter(|&i| i != first).collect();
        rest.shuffle(&mut rand::thread_rng());
        self.order = std::iter::once(first).chain(rest).collect();
    }

    pub fn append(&mut self, items: Vec<T>) {
        let start = self.items.len();
        self.items.extend(items);
        let mut new: Vec<usize> = (start..self.items.len()).collect();
        if self.shuffle {
            new.shuffle(&mut rand::thread_rng());
        }
        self.order.extend(new);
        if self.cursor.is_none() && !self.items.is_empty() {
            self.cursor = Some(self.order.len() - (self.items.len() - start));
        }
    }

    /// Insert right after the current track.
    pub fn play_next(&mut self, items: Vec<T>) {
        let start = self.items.len();
        self.items.extend(items);
        let at = self.cursor.map(|c| c + 1).unwrap_or(0);
        for (k, idx) in (start..self.items.len()).enumerate() {
            self.order.insert(at + k, idx);
        }
        if self.cursor.is_none() && !self.items.is_empty() {
            self.cursor = Some(at);
        }
    }

    pub fn current(&self) -> Option<&T> {
        self.cursor.map(|c| &self.items[self.order[c]])
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Move to the next track. `auto` is true when the current one finished
    /// by itself, which is when repeat-one applies.
    pub fn advance(&mut self, auto: bool) -> Option<&T> {
        let c = self.cursor?;
        if auto && self.repeat == Repeat::One {
            return self.current();
        }
        if c + 1 < self.order.len() {
            self.cursor = Some(c + 1);
        } else if self.repeat != Repeat::Off {
            if self.shuffle {
                let first = self.order[0];
                self.shuffle_after(first);
                self.order.rotate_left(1);
            }
            self.cursor = Some(0);
        } else {
            self.cursor = None;
            return None;
        }
        self.current()
    }

    pub fn back(&mut self) -> Option<&T> {
        let c = self.cursor?;
        if c > 0 {
            self.cursor = Some(c - 1);
        } else if self.repeat == Repeat::All {
            self.cursor = Some(self.order.len() - 1);
        }
        self.current()
    }

    pub fn jump(&mut self, position: usize) -> Option<&T> {
        if position < self.order.len() {
            self.cursor = Some(position);
        }
        self.current()
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if on == self.shuffle {
            return;
        }
        self.shuffle = on;
        match self.cursor {
            Some(c) => {
                let current = self.order[c];
                if on {
                    self.shuffle_after(current);
                    self.cursor = Some(0);
                } else {
                    self.order = (0..self.items.len()).collect();
                    self.cursor = Some(current);
                }
            }
            None => self.order = (0..self.items.len()).collect(),
        }
    }

    /// Tracks in play order, with the position of the current one.
    pub fn in_order(&self) -> (Vec<T>, Option<usize>) {
        (
            self.order.iter().map(|&i| self.items[i].clone()).collect(),
            self.cursor,
        )
    }

    pub fn clear(&mut self) {
        *self = Self {
            shuffle: self.shuffle,
            repeat: self.repeat,
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_playback_and_repeat() {
        let mut q = Queue::default();
        q.set(vec![1, 2, 3], 1);
        assert_eq!(q.current(), Some(&2));
        assert_eq!(q.advance(true), Some(&3));
        assert_eq!(q.advance(true), None, "ends without repeat");

        q.set(vec![1, 2, 3], 2);
        q.repeat = Repeat::All;
        assert_eq!(q.advance(true), Some(&1));
        assert_eq!(q.back(), Some(&3));

        q.repeat = Repeat::One;
        assert_eq!(
            q.advance(true),
            Some(&3),
            "repeat one replays on auto-advance"
        );
        assert_eq!(q.advance(false), Some(&1), "manual skip still moves");
    }

    #[test]
    fn shuffle_keeps_current_and_visits_everything() {
        let mut q = Queue::default();
        q.set((0..50).collect(), 10);
        q.set_shuffle(true);
        assert_eq!(q.current(), Some(&10));
        let mut seen = vec![10];
        while let Some(x) = q.advance(true) {
            seen.push(*x);
        }
        seen.sort();
        assert_eq!(seen, (0..50).collect::<Vec<_>>());

        q.set((0..5).collect(), 3);
        q.set_shuffle(false);
        assert_eq!(q.current(), Some(&3));
    }

    #[test]
    fn play_next_and_append() {
        let mut q = Queue::default();
        q.set(vec!["a", "b"], 0);
        q.play_next(vec!["x"]);
        q.append(vec!["z"]);
        assert_eq!(q.in_order().0, vec!["a", "x", "b", "z"]);
        let mut empty: Queue<&str> = Queue::default();
        empty.append(vec!["q"]);
        assert_eq!(empty.current(), Some(&"q"));
    }
}
