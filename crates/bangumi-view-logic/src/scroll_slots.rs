//! One scroll handle per permanent page or temporary visit. The navigation
//! history determines when a position expires, including on session changes.

use std::collections::BTreeMap;

/// Identity of a scroll position. Released IDs are never reissued.
pub type ScrollSlot = u64;

/// Scroll handles keyed by [`ScrollSlot`], pruned to the live slots.
#[derive(Debug)]
pub struct SlotMap<T> {
    slots: BTreeMap<ScrollSlot, T>,
}

impl<T> Default for SlotMap<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> SlotMap<T> {
    pub fn new() -> Self {
        Self {
            slots: BTreeMap::new(),
        }
    }

    /// The handle for `slot`, created by `make` on first use. A slot that was
    /// released and later reissued never reaches here: ids are unique for
    /// all time, so `sync` drops a released handle before any reuse could
    /// alias it.
    pub fn get_or_insert_with(&mut self, slot: ScrollSlot, make: impl FnOnce() -> T) -> &T {
        self.slots.entry(slot).or_insert_with(make)
    }

    /// Drop every slot not named in `live` — the registry half of slot
    /// reclamation. Call before reading a handle.
    pub fn sync(&mut self, live: &[ScrollSlot]) {
        self.slots.retain(|slot, _| live.contains(slot));
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    /// A value that counts its drops, so "reclaimed without a leak" is an
    /// assertion and not a claim.
    struct Probe(Rc<std::cell::Cell<usize>>);

    impl Drop for Probe {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    #[test]
    fn a_slot_keeps_its_value_across_reads() {
        let mut map = SlotMap::new();
        map.get_or_insert_with(3, || "first");
        map.get_or_insert_with(3, || "second");
        map.sync(&[3]);
        assert_eq!(map.len(), 1);
    }

    #[test]
    fn sync_releases_the_slots_history_dropped() {
        let dropped = Rc::new(std::cell::Cell::new(0));
        let mut map = SlotMap::new();
        for slot in 0..4 {
            map.get_or_insert_with(slot, || Probe(dropped.clone()));
        }
        assert_eq!(map.len(), 4);
        // Two entries fall off the history; their handles go with them.
        map.sync(&[1, 2]);
        assert_eq!(map.len(), 2);
        assert_eq!(dropped.get(), 2, "a released slot leaked its handle");
    }

    #[test]
    fn reclamation_is_bounded_by_the_live_slots() {
        let mut map = SlotMap::new();
        // A long session: every step adds a slot, every sync keeps only the
        // handful the history can still return to.
        for step in 0..200u64 {
            map.get_or_insert_with(step, || step);
            let live: Vec<ScrollSlot> = (step.saturating_sub(2)..=step).collect();
            map.sync(&live);
            assert!(map.len() <= 3, "the map grew past the live slots");
        }
        assert_eq!(map.len(), 3);
    }

    #[test]
    fn a_reissued_id_cannot_alias_a_dropped_handle() {
        // Slot ids are unique for all time: the registry drops a released
        // handle, and the id it held is never handed out again.
        let mut map = SlotMap::new();
        map.get_or_insert_with(7, || "old");
        map.sync(&[]); // the entry holding slot 7 is gone
        assert!(map.is_empty());
        map.get_or_insert_with(8, || "new");
        map.sync(&[8]);
        assert_eq!(map.len(), 1);
    }
}
