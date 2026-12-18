/// Generic bounded undo/redo stack for state snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoStack<T> {
    past: Vec<T>,
    future: Vec<T>,
    capacity: usize,
}

impl<T> Default for UndoStack<T> {
    fn default() -> Self {
        Self::new(200)
    }
}

impl<T> UndoStack<T> {
    pub fn new(capacity: usize) -> Self {
        Self {
            past: Vec::new(),
            future: Vec::new(),
            capacity: capacity.max(1),
        }
    }

    pub fn clear(&mut self) {
        self.past.clear();
        self.future.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Record a previous state before applying a mutation. Clears the redo stack.
    pub fn push(&mut self, prev: T)
    where
        T: PartialEq,
    {
        if self.past.last() == Some(&prev) {
            return;
        }
        self.past.push(prev);
        if self.past.len() > self.capacity {
            self.past.remove(0);
        }
        self.future.clear();
    }

    /// Pop the most recent snapshot, pushing `current` onto the redo stack.
    pub fn undo(&mut self, current: T) -> Option<T> {
        let prev = self.past.pop()?;
        self.future.push(current);
        Some(prev)
    }

    /// Pop the most recent undone snapshot, pushing `current` onto the undo stack.
    pub fn redo(&mut self, current: T) -> Option<T> {
        let next = self.future.pop()?;
        self.past.push(current);
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_roundtrip_and_branch_clear() {
        let mut s = UndoStack::new(10);
        assert!(!s.can_undo());
        assert!(!s.can_redo());

        s.push("v0".to_string());
        s.push("v1".to_string());
        let cur = "v2".to_string();

        let cur = s.undo(cur).unwrap();
        assert_eq!(cur, "v1");
        let cur = s.undo(cur).unwrap();
        assert_eq!(cur, "v0");
        assert!(s.undo(cur.clone()).is_none());

        let cur = s.redo(cur).unwrap();
        assert_eq!(cur, "v1");

        // New edit clears redo history
        s.push(cur);
        assert!(!s.can_redo());
    }
}
