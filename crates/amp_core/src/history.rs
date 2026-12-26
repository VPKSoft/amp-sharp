//! Going back and forward in the played tracks.

use std::collections::VecDeque;

/// Items that can be undone and redone. The oldest ones are dropped when the capacity is exceeded.
#[derive(Debug, Clone)]
pub struct History<T> {
    undo: VecDeque<T>,
    redo: Vec<T>,
    capacity: Option<usize>,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
            capacity: None,
        }
    }
}

impl<T: Clone> History<T> {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity: Some(capacity),
            ..Self::default()
        }
    }

    /// Adds a new item. The items that were undone can't be redone after this.
    pub fn add(&mut self, item: T) {
        self.redo.clear();
        self.undo.push_back(item);
        if self
            .capacity
            .is_some_and(|capacity| self.undo.len() > capacity)
        {
            self.undo.pop_front();
        }
    }

    pub fn undo(&mut self) -> Option<T> {
        let item = self.undo.pop_back()?;
        self.redo.push(item.clone());
        Some(item)
    }

    pub fn redo(&mut self) -> Option<T> {
        let item = self.redo.pop()?;
        self.undo.push_back(item.clone());
        Some(item)
    }

    /// The newest item that isn't undone.
    pub fn last(&self) -> Option<&T> {
        self.undo.back()
    }

    pub fn undo_count(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_count(&self) -> usize {
        self.redo.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ten(mut history: History<i32>) -> History<i32> {
        (1..=10).for_each(|i| history.add(i));
        history
    }

    // The first three tests are ported from UndoRedoStackTests.cs.

    #[test]
    fn basics() {
        let mut history = ten(History::default());
        assert_eq!(history.undo_count(), 10);
        assert_eq!(history.undo(), Some(10));
        assert_eq!(history.redo(), Some(10));
        while history.undo().is_some() {}
        assert_eq!(history.redo(), Some(1));
        history.redo();
        history.redo();
        assert_eq!(history.redo(), Some(4));
    }

    #[test]
    fn capacity_drops_the_oldest() {
        let mut history = ten(History::with_capacity(5));
        for i in (6..=10).rev() {
            assert_eq!(history.undo(), Some(i));
        }
        assert_eq!(history.undo_count(), 0);
        assert_eq!(history.undo(), None);
    }

    #[test]
    fn unlimited_can_undo_everything() {
        let mut history = ten(History::default());
        for _ in 0..10 {
            assert!(history.undo().is_some());
        }
        assert_eq!(history.undo(), None);
    }

    #[test]
    fn a_new_item_clears_redo() {
        let mut history = ten(History::default());
        history.undo();
        assert_eq!(history.redo_count(), 1);
        history.add(11);
        assert_eq!(history.redo(), None);
        assert_eq!(history.undo(), Some(11));
    }
}
