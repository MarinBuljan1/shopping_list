use std::collections::HashSet;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use yew::Reducible;

use crate::date::DateValue;

pub const SCHEMA_VERSION: u8 = 1;
pub type EntryId = u64;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum PlanEntry {
    Heading {
        id: EntryId,
        name: String,
    },
    Item {
        id: EntryId,
        name: String,
        needed: bool,
        default_expiry_days: Option<u16>,
        note: String,
    },
}

impl PlanEntry {
    pub fn id(&self) -> EntryId {
        match self {
            Self::Heading { id, .. } | Self::Item { id, .. } => *id,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub enum DateMode {
    Default,
    Manual,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct ShopItemState {
    pub item_id: EntryId,
    pub picked_up: bool,
    pub expiry_date: Option<DateValue>,
    pub date_mode: DateMode,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct ExpiryItem {
    pub id: EntryId,
    pub name: String,
    pub expiry_date: DateValue,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UndoExpiry {
    pub item: ExpiryItem,
    pub original_index: usize,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct AppState {
    pub schema_version: u8,
    pub next_id: EntryId,
    pub plan_entries: Vec<PlanEntry>,
    pub shop_items: Vec<ShopItemState>,
    pub expiry_items: Vec<ExpiryItem>,
    #[serde(skip)]
    pub undo_expiry: Option<UndoExpiry>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            next_id: 1,
            plan_entries: Vec::new(),
            shop_items: Vec::new(),
            expiry_items: Vec::new(),
            undo_expiry: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MovePlacement {
    Before,
    After,
}

pub enum AppAction {
    AddItem(String),
    AddHeading(String),
    RenameEntry {
        id: EntryId,
        name: String,
    },
    DeleteEntry(EntryId),
    MoveEntry {
        dragged_id: EntryId,
        target_id: EntryId,
        placement: MovePlacement,
    },
    SetNeeded {
        id: EntryId,
        needed: bool,
        today: DateValue,
    },
    SetDefaultExpiry {
        id: EntryId,
        days: Option<u16>,
        today: DateValue,
    },
    SetNote {
        id: EntryId,
        note: String,
    },
    SetPickedUp {
        id: EntryId,
        picked_up: bool,
        today: DateValue,
    },
    SetShopExpiry {
        id: EntryId,
        expiry_date: Option<DateValue>,
    },
    FinishShop(DateValue),
    SetTrackedExpiry {
        id: EntryId,
        expiry_date: DateValue,
    },
    UseExpiry(EntryId),
    RestoreExpiry,
    ClearUndo(EntryId),
}

impl AppState {
    pub fn prepare_for_today(&mut self, today: DateValue) {
        let needed_ids: HashSet<EntryId> = self
            .plan_entries
            .iter()
            .filter_map(|entry| match entry {
                PlanEntry::Item {
                    id, needed: true, ..
                } => Some(*id),
                _ => None,
            })
            .collect();

        self.shop_items
            .retain(|shop_item| needed_ids.contains(&shop_item.item_id));

        let missing_items: Vec<(EntryId, Option<u16>)> = self
            .plan_entries
            .iter()
            .filter_map(|entry| match entry {
                PlanEntry::Item {
                    id,
                    needed: true,
                    default_expiry_days,
                    ..
                } if self.shop_item(*id).is_none() => Some((*id, *default_expiry_days)),
                _ => None,
            })
            .collect();

        for (id, default_days) in missing_items {
            self.shop_items
                .push(Self::new_shop_item(id, default_days, today));
        }

        let defaults: Vec<(EntryId, Option<u16>)> = self
            .plan_entries
            .iter()
            .filter_map(|entry| match entry {
                PlanEntry::Item {
                    id,
                    default_expiry_days,
                    ..
                } => Some((*id, *default_expiry_days)),
                _ => None,
            })
            .collect();

        for (id, default_days) in defaults {
            if let Some(shop_item) = self.shop_item_mut(id) {
                if !shop_item.picked_up && shop_item.date_mode == DateMode::Default {
                    shop_item.expiry_date = default_date(default_days, today);
                }
            }
        }
    }

    pub fn shop_item(&self, id: EntryId) -> Option<&ShopItemState> {
        self.shop_items.iter().find(|item| item.item_id == id)
    }

    fn shop_item_mut(&mut self, id: EntryId) -> Option<&mut ShopItemState> {
        self.shop_items.iter_mut().find(|item| item.item_id == id)
    }

    fn next_id(&mut self) -> EntryId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn new_shop_item(id: EntryId, default_days: Option<u16>, today: DateValue) -> ShopItemState {
        ShopItemState {
            item_id: id,
            picked_up: false,
            expiry_date: default_date(default_days, today),
            date_mode: DateMode::Default,
        }
    }

    fn apply(&mut self, action: AppAction) {
        match action {
            AppAction::AddItem(name) => self.add_item(name),
            AppAction::AddHeading(name) => self.add_heading(name),
            AppAction::RenameEntry { id, name } => self.rename_entry(id, name),
            AppAction::DeleteEntry(id) => self.delete_entry(id),
            AppAction::MoveEntry {
                dragged_id,
                target_id,
                placement,
            } => self.move_entry(dragged_id, target_id, placement),
            AppAction::SetNeeded { id, needed, today } => self.set_needed(id, needed, today),
            AppAction::SetDefaultExpiry { id, days, today } => {
                self.set_default_expiry(id, days, today)
            }
            AppAction::SetNote { id, note } => self.set_note(id, note),
            AppAction::SetPickedUp {
                id,
                picked_up,
                today,
            } => self.set_picked_up(id, picked_up, today),
            AppAction::SetShopExpiry { id, expiry_date } => {
                if let Some(item) = self.shop_item_mut(id) {
                    item.expiry_date = expiry_date;
                    item.date_mode = DateMode::Manual;
                }
            }
            AppAction::FinishShop(today) => self.finish_shop(today),
            AppAction::SetTrackedExpiry { id, expiry_date } => {
                if let Some(item) = self.expiry_items.iter_mut().find(|item| item.id == id) {
                    item.expiry_date = expiry_date;
                }
            }
            AppAction::UseExpiry(id) => self.use_expiry(id),
            AppAction::RestoreExpiry => self.restore_expiry(),
            AppAction::ClearUndo(id) => {
                if self
                    .undo_expiry
                    .as_ref()
                    .is_some_and(|undo| undo.item.id == id)
                {
                    self.undo_expiry = None;
                }
            }
        }
    }

    fn add_item(&mut self, name: String) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let id = self.next_id();
        self.plan_entries.push(PlanEntry::Item {
            id,
            name: name.to_owned(),
            needed: false,
            default_expiry_days: None,
            note: String::new(),
        });
    }

    fn add_heading(&mut self, name: String) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let id = self.next_id();
        self.plan_entries.push(PlanEntry::Heading {
            id,
            name: name.to_owned(),
        });
    }

    fn rename_entry(&mut self, id: EntryId, name: String) {
        if let Some(entry) = self.plan_entries.iter_mut().find(|entry| entry.id() == id) {
            match entry {
                PlanEntry::Heading {
                    name: entry_name, ..
                }
                | PlanEntry::Item {
                    name: entry_name, ..
                } => *entry_name = name,
            }
        }
    }

    fn delete_entry(&mut self, id: EntryId) {
        self.plan_entries.retain(|entry| entry.id() != id);
        self.shop_items.retain(|item| item.item_id != id);
    }

    fn move_entry(&mut self, dragged_id: EntryId, target_id: EntryId, placement: MovePlacement) {
        if dragged_id == target_id {
            return;
        }
        let Some(dragged_index) = self
            .plan_entries
            .iter()
            .position(|entry| entry.id() == dragged_id)
        else {
            return;
        };
        let dragged_entry = self.plan_entries.remove(dragged_index);
        let Some(target_index) = self
            .plan_entries
            .iter()
            .position(|entry| entry.id() == target_id)
        else {
            self.plan_entries.insert(dragged_index, dragged_entry);
            return;
        };
        let insert_index = target_index + usize::from(placement == MovePlacement::After);
        self.plan_entries.insert(insert_index, dragged_entry);
    }

    fn set_needed(&mut self, id: EntryId, needed: bool, today: DateValue) {
        let default_days = self.plan_entries.iter_mut().find_map(|entry| match entry {
            PlanEntry::Item {
                id: item_id,
                needed: item_needed,
                default_expiry_days,
                note,
                ..
            } if *item_id == id => {
                *item_needed = needed;
                if !needed {
                    note.clear();
                }
                Some(*default_expiry_days)
            }
            _ => None,
        });

        if needed {
            if self.shop_item(id).is_none() {
                self.shop_items
                    .push(Self::new_shop_item(id, default_days.flatten(), today));
            }
        } else {
            self.shop_items.retain(|item| item.item_id != id);
        }
    }

    fn set_default_expiry(&mut self, id: EntryId, days: Option<u16>, today: DateValue) {
        if let Some(PlanEntry::Item {
            default_expiry_days,
            ..
        }) = self.plan_entries.iter_mut().find(|entry| entry.id() == id)
        {
            *default_expiry_days = days;
        }

        if let Some(shop_item) = self.shop_item_mut(id) {
            if !shop_item.picked_up && shop_item.date_mode == DateMode::Default {
                shop_item.expiry_date = default_date(days, today);
            }
        }
    }

    fn set_note(&mut self, id: EntryId, note: String) {
        if let Some(PlanEntry::Item {
            note: item_note, ..
        }) = self.plan_entries.iter_mut().find(|entry| entry.id() == id)
        {
            *item_note = note;
        }
    }

    fn set_picked_up(&mut self, id: EntryId, picked_up: bool, today: DateValue) {
        let default_days = self.plan_entries.iter().find_map(|entry| match entry {
            PlanEntry::Item {
                id: item_id,
                default_expiry_days,
                ..
            } if *item_id == id => Some(*default_expiry_days),
            _ => None,
        });
        if let Some(shop_item) = self.shop_item_mut(id) {
            if shop_item.date_mode == DateMode::Default {
                shop_item.expiry_date = default_date(default_days.flatten(), today);
            }
            shop_item.picked_up = picked_up;
        }
    }

    fn finish_shop(&mut self, today: DateValue) {
        let purchased_ids: HashSet<EntryId> = self
            .shop_items
            .iter()
            .filter(|item| item.picked_up)
            .map(|item| item.item_id)
            .collect();

        let purchased_items: Vec<(String, Option<DateValue>)> = self
            .plan_entries
            .iter()
            .filter_map(|entry| match entry {
                PlanEntry::Item { id, name, .. } if purchased_ids.contains(id) => self
                    .shop_item(*id)
                    .map(|shop_item| (name.clone(), shop_item.expiry_date)),
                _ => None,
            })
            .collect();

        for entry in &mut self.plan_entries {
            if let PlanEntry::Item {
                id, needed, note, ..
            } = entry
            {
                if purchased_ids.contains(id) {
                    *needed = false;
                    note.clear();
                }
            }
        }

        self.shop_items
            .retain(|item| !purchased_ids.contains(&item.item_id));

        for (name, expiry_date) in purchased_items {
            if let Some(expiry_date) = expiry_date {
                let id = self.next_id();
                self.expiry_items.push(ExpiryItem {
                    id,
                    name,
                    expiry_date,
                });
            }
        }

        self.prepare_for_today(today);
        for shop_item in &mut self.shop_items {
            shop_item.picked_up = false;
            shop_item.date_mode = DateMode::Default;
        }
        self.prepare_for_today(today);
        self.undo_expiry = None;
    }

    fn use_expiry(&mut self, id: EntryId) {
        if let Some(index) = self.expiry_items.iter().position(|item| item.id == id) {
            let item = self.expiry_items.remove(index);
            self.undo_expiry = Some(UndoExpiry {
                item,
                original_index: index,
            });
        }
    }

    fn restore_expiry(&mut self) {
        if let Some(undo) = self.undo_expiry.take() {
            let index = undo.original_index.min(self.expiry_items.len());
            self.expiry_items.insert(index, undo.item);
        }
    }
}

impl Reducible for AppState {
    type Action = AppAction;

    fn reduce(self: Rc<Self>, action: Self::Action) -> Rc<Self> {
        let mut next_state = (*self).clone();
        next_state.apply(action);
        Rc::new(next_state)
    }
}

fn default_date(default_days: Option<u16>, today: DateValue) -> Option<DateValue> {
    default_days.map(|days| today.add_days(i32::from(days)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> DateValue {
        DateValue::from_ymd(2026, 8, 19)
    }

    fn item(id: EntryId, name: &str, needed: bool, expiry_days: Option<u16>) -> PlanEntry {
        PlanEntry::Item {
            id,
            name: name.to_owned(),
            needed,
            default_expiry_days: expiry_days,
            note: String::new(),
        }
    }

    #[test]
    fn selected_items_receive_their_default_expiry() {
        let mut state = AppState {
            next_id: 2,
            plan_entries: vec![item(1, "Milk", false, Some(10))],
            ..AppState::default()
        };

        state.apply(AppAction::SetNeeded {
            id: 1,
            needed: true,
            today: today(),
        });

        assert_eq!(state.shop_items.len(), 1);
        assert_eq!(
            state.shop_items[0].expiry_date,
            Some(DateValue::from_ymd(2026, 8, 29))
        );
    }

    #[test]
    fn finishing_shop_tracks_purchased_and_retains_unpurchased_items() {
        let mut state = AppState {
            next_id: 3,
            plan_entries: vec![
                item(1, "Milk", true, Some(10)),
                item(2, "Bread", true, None),
            ],
            shop_items: vec![
                AppState::new_shop_item(1, Some(10), today()),
                AppState::new_shop_item(2, None, today()),
            ],
            ..AppState::default()
        };
        state.shop_items[0].picked_up = true;

        state.apply(AppAction::FinishShop(today()));

        assert_eq!(state.expiry_items.len(), 1);
        assert_eq!(state.expiry_items[0].name, "Milk");
        assert_eq!(state.shop_items.len(), 1);
        assert_eq!(state.shop_items[0].item_id, 2);
        assert!(matches!(
            state.plan_entries[0],
            PlanEntry::Item { needed: false, .. }
        ));
        assert!(matches!(
            state.plan_entries[1],
            PlanEntry::Item { needed: true, .. }
        ));
    }

    #[test]
    fn undo_restores_used_expiry_item() {
        let tracked = ExpiryItem {
            id: 4,
            name: "Yoghurt".to_owned(),
            expiry_date: today(),
        };
        let mut state = AppState {
            expiry_items: vec![tracked.clone()],
            ..AppState::default()
        };

        state.apply(AppAction::UseExpiry(4));
        assert!(state.expiry_items.is_empty());

        state.apply(AppAction::RestoreExpiry);
        assert_eq!(state.expiry_items, vec![tracked]);
    }
}
