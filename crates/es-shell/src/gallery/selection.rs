use super::model::Item;
use std::collections::HashSet;
use uuid::Uuid;

/// The picked items, the one the keyboard is on, and where a Shift range starts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Selection {
    picked: HashSet<Uuid>,
    cursor: Option<Uuid>,
    anchor: Option<Uuid>,
}

impl Selection {
    pub fn contains(&self, id: Uuid) -> bool {
        self.picked.contains(&id)
    }

    pub fn len(&self) -> usize {
        self.picked.len()
    }

    pub fn is_empty(&self) -> bool {
        self.picked.is_empty()
    }

    pub fn cursor(&self) -> Option<Uuid> {
        self.cursor
    }

    pub fn picked(&self) -> &HashSet<Uuid> {
        &self.picked
    }

    /// The picked items in the order shown.
    pub fn ids(&self, shown: &[Item]) -> Vec<Uuid> {
        shown
            .iter()
            .map(|i| i.id)
            .filter(|id| self.picked.contains(id))
            .collect()
    }

    pub fn only(&mut self, id: Uuid) {
        self.picked = HashSet::from([id]);
        self.cursor = Some(id);
        self.anchor = Some(id);
    }

    pub fn toggle(&mut self, id: Uuid) {
        if !self.picked.remove(&id) {
            self.picked.insert(id);
        }
        self.cursor = Some(id);
        self.anchor = Some(id);
    }

    /// Picks everything from the anchor to `id`; `keep` adds to what is picked instead of replacing it.
    pub fn extend(&mut self, id: Uuid, shown: &[Item], keep: bool) {
        let at = |id: Uuid| shown.iter().position(|i| i.id == id);
        let Some(to) = at(id) else { return };
        let from = self.anchor.or(self.cursor).and_then(at).unwrap_or(to);
        if !keep {
            self.picked.clear();
        }
        self.picked
            .extend(shown[from.min(to)..=from.max(to)].iter().map(|i| i.id));
        self.anchor = Some(shown[from].id);
        self.cursor = Some(id);
    }

    pub fn all(&mut self, shown: &[Item]) {
        self.picked = shown.iter().map(|i| i.id).collect();
        self.cursor = self.cursor.or(shown.first().map(|i| i.id));
    }

    /// The keyboard stays where it was, so the next arrow key continues from there.
    pub fn clear(&mut self) {
        self.picked.clear();
        self.anchor = None;
    }

    pub fn set(&mut self, picked: HashSet<Uuid>, cursor: Option<Uuid>) {
        self.picked = picked;
        self.cursor = cursor.or(self.cursor);
        self.anchor = self.cursor;
    }

    pub fn move_cursor(&mut self, id: Uuid) {
        self.cursor = Some(id);
        self.anchor = Some(id);
    }

    /// Lets go of everything no longer shown, so an action never reaches an item out of sight. A keyboard
    /// position that went moves to the item now in its place.
    pub fn retain(&mut self, before: &[Item], shown: &[Item]) {
        let there: HashSet<Uuid> = shown.iter().map(|i| i.id).collect();
        self.picked.retain(|id| there.contains(id));
        self.anchor = self.anchor.filter(|id| there.contains(id));
        self.cursor = self.cursor.and_then(|id| {
            if there.contains(&id) {
                return Some(id);
            }
            let at = before.iter().position(|i| i.id == id)?;
            before[at..]
                .iter()
                .chain(before[..at].iter().rev())
                .map(|i| i.id)
                .find(|id| there.contains(id))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::MediaKind;
    use super::*;
    use time::OffsetDateTime;

    fn items(n: u128) -> Vec<Item> {
        (0..n)
            .map(|i| Item {
                id: Uuid::from_u128(i),
                name: i.to_string(),
                file: Default::default(),
                created_at: OffsetDateTime::UNIX_EPOCH,
                kind: MediaKind::Screenshot,
                duration_secs: None,
                bytes: 0,
                pixel_size: None,
                project: None,
                share: None,
                local: true,
            })
            .collect()
    }

    fn id(i: u128) -> Uuid {
        Uuid::from_u128(i)
    }

    fn picked(s: &Selection, shown: &[Item]) -> Vec<u128> {
        s.ids(shown).iter().map(|i| i.as_u128()).collect()
    }

    #[test]
    fn a_shift_range_turns_around_its_anchor_instead_of_growing() {
        let shown = items(8);
        let mut s = Selection::default();
        s.only(id(4));
        s.extend(id(6), &shown, false);
        assert_eq!(picked(&s, &shown), [4, 5, 6]);
        s.extend(id(2), &shown, false);
        assert_eq!(picked(&s, &shown), [2, 3, 4]);
    }

    #[test]
    fn ctrl_picks_one_by_one_and_ctrl_shift_adds_a_range() {
        let shown = items(8);
        let mut s = Selection::default();
        s.only(id(0));
        s.toggle(id(4));
        s.extend(id(6), &shown, true);
        assert_eq!(picked(&s, &shown), [0, 4, 5, 6]);
        s.toggle(id(5));
        assert_eq!(picked(&s, &shown), [0, 4, 6]);
    }

    #[test]
    fn a_filter_lets_go_of_hidden_items_for_good() {
        let before = items(6);
        let mut s = Selection::default();
        s.all(&before);
        let shown: Vec<Item> = before[..2].to_vec();
        s.retain(&before, &shown);
        s.retain(&shown, &before);
        assert_eq!(picked(&s, &before), [0, 1]);
    }

    #[test]
    fn after_a_delete_the_keyboard_is_on_the_next_item_with_nothing_picked() {
        let before = items(4);
        let mut s = Selection::default();
        s.only(id(1));
        let after: Vec<Item> = before.iter().filter(|i| i.id != id(1)).cloned().collect();
        s.retain(&before, &after);
        assert_eq!((s.cursor(), s.is_empty()), (Some(id(2)), true));

        s.only(id(3));
        s.retain(&after, &after[..2]);
        assert_eq!(s.cursor(), Some(id(2)), "the last item falls back");
    }
}
