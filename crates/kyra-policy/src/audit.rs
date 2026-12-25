use std::collections::VecDeque;
use std::time::SystemTime;

/// One policy decision and its outcome, for the Actions screen and the log.
#[derive(Debug, Clone, PartialEq)]
pub struct AuditEntry {
    pub at: SystemTime,
    /// Where the action came from: "router", "brain", "mcp".
    pub source: String,
    pub action: String,
    pub risk: String,
    pub reason: String,
    pub outcome: String,
}

/// A fixed-size ring of recent decisions. Old entries fall off; nothing grows unbounded.
#[derive(Debug)]
pub struct AuditRing {
    capacity: usize,
    entries: VecDeque<AuditEntry>,
}

impl AuditRing {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: VecDeque::with_capacity(capacity.max(1)),
        }
    }

    pub fn push(&mut self, entry: AuditEntry) {
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    /// Newest first.
    pub fn recent(&self) -> impl Iterator<Item = &AuditEntry> {
        self.entries.iter().rev()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_is_bounded() {
        let mut ring = AuditRing::new(2);
        for i in 0..5 {
            ring.push(AuditEntry {
                at: SystemTime::now(),
                source: "router".into(),
                action: format!("a{i}"),
                risk: "ALLOW".into(),
                reason: String::new(),
                outcome: "OK".into(),
            });
        }
        assert_eq!(ring.len(), 2);
        assert_eq!(ring.recent().next().unwrap().action, "a4");
    }
}
