//! A priority queue with an order of its own among equals.
//!
//! why: which of two equally good items comes out first decides which way a route
//! goes, and the standard heap orders them differently.

/// why: `before` decides what comes out first. The heap does not assume a numeric key.
#[derive(Debug, Clone)]
pub struct MinHeap<T, F> {
    items: Vec<T>,
    before: F,
}

impl<T, F: Fn(&T, &T) -> bool> MinHeap<T, F> {
    pub fn new(before: F) -> Self {
        Self {
            items: Vec::new(),
            before,
        }
    }

    fn is_before(&self, a: usize, b: usize) -> bool {
        match (self.items.get(a), self.items.get(b)) {
            (Some(a), Some(b)) => (self.before)(a, b),
            _ => false,
        }
    }

    pub fn push(&mut self, item: T) {
        let mut at = self.items.len();
        self.items.push(item);
        while at > 0 {
            let parent = (at - 1) / 2;
            if !self.is_before(at, parent) {
                break;
            }
            self.items.swap(at, parent);
            at = parent;
        }
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.items.is_empty() {
            return None;
        }
        let top = self.items.swap_remove(0);
        let mut at = 0;
        loop {
            let left = at * 2 + 1;
            let right = left + 1;
            let child = if self.is_before(right, left) {
                right
            } else {
                left
            };
            if !self.is_before(child, at) {
                return Some(top);
            }
            self.items.swap(at, child);
            at = child;
        }
    }
}

#[cfg(test)]
mod tests;
