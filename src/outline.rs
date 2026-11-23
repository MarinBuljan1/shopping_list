//! Headings form a flat outline. A heading owns rows up to the next heading
//! at its level or above. Items inherit the nearest heading's indentation.
use std::ops::Range;

use crate::model::{EntryId, MovePlacement, PlanEntry};

pub const MAX_HEADING_LEVEL: u8 = 2;

#[derive(Clone, Copy, PartialEq)]
pub enum ListSection {
    Plan,
    Shop,
}

#[derive(Clone, Copy)]
pub enum HeadingShift {
    Indent,
    Outdent,
}

pub struct OutlineRow {
    pub index: usize,
    pub level: u8,
}

pub fn group_range(entries: &[PlanEntry], index: usize) -> Range<usize> {
    let Some(PlanEntry::Heading { level, .. }) = entries.get(index) else {
        return index..index + 1;
    };
    let end = entries[index + 1..]
        .iter()
        .position(|entry| matches!(entry, PlanEntry::Heading { level: next, .. } if next <= level))
        .map_or(entries.len(), |offset| index + 1 + offset);
    index..end
}

/// Include ancestors of needed Shop items, but omit empty Shop headings.
/// Collapsing a parent does not change its children's own collapse settings.
pub fn visible_rows(entries: &[PlanEntry], section: ListSection) -> Vec<OutlineRow> {
    let mut rows = Vec::new();
    let mut item_level = 0;
    let mut hidden_below = None;
    for (index, entry) in entries.iter().enumerate() {
        match entry {
            PlanEntry::Heading {
                level,
                collapsed_plan,
                collapsed_shop,
                revealed_in_plan,
                ..
            } => {
                item_level = *level;
                if hidden_below.is_some_and(|hidden| *level <= hidden) {
                    hidden_below = None;
                }
                if hidden_below.is_some() && !(section == ListSection::Plan && *revealed_in_plan) {
                    continue;
                }
                if section == ListSection::Shop
                    && !entries[group_range(entries, index)]
                        .iter()
                        .any(|entry| matches!(entry, PlanEntry::Item { needed: true, .. }))
                {
                    continue;
                }
                rows.push(OutlineRow {
                    index,
                    level: *level,
                });
                let collapsed = match section {
                    ListSection::Plan => *collapsed_plan,
                    ListSection::Shop => *collapsed_shop,
                };
                if collapsed {
                    hidden_below = Some(hidden_below.map_or(*level, |hidden| hidden.min(*level)));
                }
            }
            PlanEntry::Item {
                needed,
                revealed_in_plan,
                ..
            } => {
                let visible =
                    hidden_below.is_none() || (section == ListSection::Plan && *revealed_in_plan);
                if visible && (section == ListSection::Plan || *needed) {
                    rows.push(OutlineRow {
                        index,
                        level: hidden_below.unwrap_or(item_level),
                    });
                }
            }
        }
    }
    rows
}

/// Used when loading stored outlines: never allow skipped or excessive levels.
pub fn normalize_levels(entries: &mut [PlanEntry]) {
    let mut maximum = 0;
    for entry in entries {
        if let PlanEntry::Heading { level, .. } = entry {
            *level = (*level).min(maximum).min(MAX_HEADING_LEVEL);
            maximum = *level + 1;
        }
    }
}

/// Reveal only the new or moved row, leaving its containing sections folded.
pub fn reveal_entry(entries: &mut [PlanEntry], id: EntryId) {
    let Some(index) = entries.iter().position(|entry| entry.id() == id) else {
        return;
    };
    let mut below = match entries[index] {
        PlanEntry::Heading { level, .. } => level,
        _ => MAX_HEADING_LEVEL + 1,
    };
    let mut hidden = false;
    for entry in entries[..index].iter().rev() {
        if let PlanEntry::Heading {
            level,
            collapsed_plan,
            ..
        } = entry
        {
            if *level < below {
                hidden |= *collapsed_plan;
                below = *level;
            }
        }
    }
    match &mut entries[index] {
        PlanEntry::Heading {
            revealed_in_plan, ..
        }
        | PlanEntry::Item {
            revealed_in_plan, ..
        } => *revealed_in_plan = hidden,
    }
}

/// An explicit toggle restores normal visibility for that heading's contents.
pub fn clear_section_reveals(entries: &mut [PlanEntry], id: EntryId) {
    let Some(index) = entries.iter().position(|entry| entry.id() == id) else {
        return;
    };
    if !matches!(entries[index], PlanEntry::Heading { .. }) {
        return;
    }
    let end = group_range(entries, index).end;
    for entry in &mut entries[index + 1..end] {
        match entry {
            PlanEntry::Heading {
                revealed_in_plan, ..
            }
            | PlanEntry::Item {
                revealed_in_plan, ..
            } => *revealed_in_plan = false,
        }
    }
}

/// Carry hidden contents with a folded heading, leaving other visible rows
/// (and the sections of visible subheadings) available as independent targets.
pub fn moving_rows(entries: &[PlanEntry], index: usize, visible: &[OutlineRow]) -> Vec<usize> {
    if !matches!(
        entries.get(index),
        Some(PlanEntry::Heading {
            collapsed_plan: true,
            ..
        })
    ) {
        return vec![index];
    }
    let mut moving = vec![index];
    let end = group_range(entries, index).end;
    let mut child = index + 1;
    while child < end {
        if visible.iter().any(|row| row.index == child) {
            child = if matches!(
                entries[child],
                PlanEntry::Heading {
                    collapsed_plan: true,
                    ..
                }
            ) {
                group_range(entries, child).end
            } else {
                child + 1
            };
        } else {
            moving.push(child);
            child += 1;
        }
    }
    moving
}

pub fn shift_heading(entries: &mut Vec<PlanEntry>, id: EntryId, direction: HeadingShift) {
    let Some(index) = entries.iter().position(|entry| entry.id() == id) else {
        return;
    };
    let PlanEntry::Heading { level, .. } = entries[index] else {
        return;
    };
    let range = group_range(entries, index);
    match direction {
        HeadingShift::Indent => {
            let previous_sibling = entries[..index].iter().rev().find_map(|entry| match entry {
                PlanEntry::Heading {
                    level: previous, ..
                } if *previous <= level => Some(*previous),
                _ => None,
            });
            let deepest = entries[range.clone()]
                .iter()
                .filter_map(|entry| match entry {
                    PlanEntry::Heading { level, .. } => Some(*level),
                    _ => None,
                })
                .max()
                .unwrap_or(level);
            if previous_sibling != Some(level) || deepest >= MAX_HEADING_LEVEL {
                return;
            }
            change_group_levels(&mut entries[range], 1);
        }
        HeadingShift::Outdent => {
            if level == 0 {
                return;
            }
            let Some(parent) = entries[..index].iter().rposition(|entry|
                matches!(entry, PlanEntry::Heading { level: parent, .. } if *parent < level)
            ) else { return; };
            // Move beyond the parent's remaining children so outdenting does
            // not accidentally adopt the following siblings.
            let destination = group_range(entries, parent).end - range.len();
            let mut group: Vec<_> = entries.drain(range).collect();
            change_group_levels(&mut group, -1);
            entries.splice(destination..destination, group);
        }
    }
    reveal_entry(entries, id);
}

pub fn move_entry(
    entries: &mut Vec<PlanEntry>,
    dragged_id: EntryId,
    target_id: EntryId,
    placement: MovePlacement,
) {
    let visible = visible_rows(entries, ListSection::Plan);
    let Some(source) = visible
        .iter()
        .position(|row| entries[row.index].id() == dragged_id)
    else {
        return;
    };
    let Some(target) = visible
        .iter()
        .position(|row| entries[row.index].id() == target_id)
    else {
        return;
    };
    let destination = target + usize::from(placement == MovePlacement::After);
    let destination = destination - usize::from(source < destination);
    if destination == source {
        return;
    }

    // Hidden bodies stay attached to their folded heading. Reorder these
    // visible blocks rather than inserting a divider into a hidden body.
    let blocks: Vec<_> = visible
        .iter()
        .map(|row| moving_rows(entries, row.index, &visible))
        .collect();
    let mut block_order: Vec<_> = (0..blocks.len()).collect();
    let block = block_order.remove(source);
    block_order.insert(destination, block);
    let order: Vec<_> = block_order
        .iter()
        .flat_map(|index| blocks[*index].iter().copied())
        .collect();
    // Validate the partition before touching the list: every stored row must
    // occur exactly once, including hidden descendants of nested headings.
    let mut sorted = order.clone();
    sorted.sort_unstable();
    if !sorted.into_iter().eq(0..entries.len()) {
        return;
    }
    let mut positions = vec![0; entries.len()];
    for (position, index) in order.iter().enumerate() {
        positions[*index] = position;
    }
    let visible_ids: Vec<_> = visible.iter().map(|row| entries[row.index].id()).collect();
    let mut indexed: Vec<_> = entries.drain(..).enumerate().collect();
    indexed.sort_unstable_by_key(|(index, _)| positions[*index]);
    entries.extend(indexed.into_iter().map(|(_, entry)| entry));
    normalize_levels(entries);
    // A moved divider may change which section owns other visible rows. Keep
    // those rows visible as well, without unfolding any previously hidden rows.
    for id in visible_ids {
        reveal_entry(entries, id);
    }
}

fn change_group_levels(entries: &mut [PlanEntry], difference: i16) {
    for entry in entries {
        if let PlanEntry::Heading { level, .. } = entry {
            *level = (i16::from(*level) + difference) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heading(id: EntryId, level: u8) -> PlanEntry {
        PlanEntry::Heading {
            id,
            name: format!("Group {id}"),
            level,
            collapsed_plan: false,
            collapsed_shop: false,
            revealed_in_plan: false,
        }
    }

    fn item(id: EntryId, needed: bool) -> PlanEntry {
        PlanEntry::Item {
            id,
            name: format!("Item {id}"),
            needed,
            default_expiry_days: None,
            note: String::new(),
            revealed_in_plan: false,
        }
    }

    fn ids(entries: &[PlanEntry]) -> Vec<EntryId> {
        entries.iter().map(PlanEntry::id).collect()
    }

    fn shown(entries: &[PlanEntry], section: ListSection) -> Vec<(EntryId, u8)> {
        visible_rows(entries, section)
            .iter()
            .map(|row| (entries[row.index].id(), row.level))
            .collect()
    }

    fn levels(entries: &[PlanEntry]) -> Vec<(EntryId, u8)> {
        entries
            .iter()
            .filter_map(|entry| match entry {
                PlanEntry::Heading { id, level, .. } => Some((*id, *level)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn items_share_their_heading_indentation_at_all_three_levels() {
        let entries = vec![
            item(1, true),
            heading(2, 0),
            item(3, true),
            heading(4, 1),
            item(5, true),
            heading(6, 2),
            item(7, true),
            heading(8, 0),
        ];
        assert_eq!(
            shown(&entries, ListSection::Plan),
            vec![
                (1, 0),
                (2, 0),
                (3, 0),
                (4, 1),
                (5, 1),
                (6, 2),
                (7, 2),
                (8, 0)
            ]
        );
    }

    #[test]
    fn collapsing_a_parent_hides_all_descendants_but_not_the_next_group() {
        let mut entries = vec![
            heading(1, 0),
            heading(2, 1),
            item(3, true),
            heading(4, 0),
            item(5, true),
        ];
        if let PlanEntry::Heading { collapsed_plan, .. } = &mut entries[0] {
            *collapsed_plan = true;
        }
        assert_eq!(
            shown(&entries, ListSection::Plan),
            vec![(1, 0), (4, 0), (5, 0)]
        );
        assert_eq!(
            shown(&entries, ListSection::Shop),
            vec![(1, 0), (2, 1), (3, 1), (4, 0), (5, 0)]
        );
    }

    #[test]
    fn shop_retains_ancestors_of_needed_items_and_omits_empty_branches() {
        let entries = vec![
            heading(1, 0),
            heading(2, 1),
            item(3, false),
            heading(4, 1),
            heading(5, 2),
            item(6, true),
            heading(7, 0),
            item(8, false),
        ];
        assert_eq!(
            shown(&entries, ListSection::Shop),
            vec![(1, 0), (4, 1), (5, 2), (6, 2)]
        );
    }

    #[test]
    fn a_folded_child_stays_folded_after_its_parent_reopens() {
        let mut entries = vec![
            heading(1, 0),
            heading(2, 1),
            item(3, true),
            heading(4, 1),
            item(5, true),
        ];
        if let PlanEntry::Heading { collapsed_plan, .. } = &mut entries[0] {
            *collapsed_plan = true;
        }
        if let PlanEntry::Heading { collapsed_plan, .. } = &mut entries[1] {
            *collapsed_plan = true;
        }
        assert_eq!(shown(&entries, ListSection::Plan), vec![(1, 0)]);
        if let PlanEntry::Heading { collapsed_plan, .. } = &mut entries[0] {
            *collapsed_plan = false;
        }
        assert_eq!(
            shown(&entries, ListSection::Plan),
            vec![(1, 0), (2, 1), (4, 1), (5, 1)]
        );
    }

    #[test]
    fn headings_move_through_their_own_items_one_row_at_a_time() {
        let mut entries = vec![
            heading(1, 0),
            item(2, true),
            item(3, true),
            heading(4, 0),
            item(5, true),
        ];
        move_entry(&mut entries, 1, 2, MovePlacement::After);
        assert_eq!(ids(&entries), vec![2, 1, 3, 4, 5]);
        move_entry(&mut entries, 1, 3, MovePlacement::After);
        assert_eq!(ids(&entries), vec![2, 3, 1, 4, 5]);
        move_entry(&mut entries, 1, 2, MovePlacement::Before);
        assert_eq!(ids(&entries), vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn dropping_on_the_same_row_or_a_missing_target_changes_nothing() {
        let mut entries = vec![heading(1, 0), heading(2, 1), item(3, true), heading(4, 0)];
        let original = entries.clone();
        for target in [1, 99] {
            move_entry(&mut entries, 1, target, MovePlacement::After);
        }
        assert_eq!(entries, original);
    }

    #[test]
    fn indenting_moves_the_whole_subtree_one_level() {
        let mut entries = vec![
            heading(1, 0),
            heading(2, 0),
            heading(3, 1),
            item(4, true),
            heading(5, 0),
        ];
        shift_heading(&mut entries, 2, HeadingShift::Indent);
        assert_eq!(levels(&entries), vec![(1, 0), (2, 1), (3, 2), (5, 0)]);
        assert_eq!(ids(&entries), vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn indentation_requires_a_parent_and_cannot_exceed_three_levels() {
        let mut entries = vec![
            heading(1, 0),
            heading(2, 1),
            heading(3, 2),
            item(4, true),
            heading(5, 0),
            heading(6, 1),
            heading(7, 2),
        ];
        let original = entries.clone();
        for id in [1, 2, 3, 5] {
            shift_heading(&mut entries, id, HeadingShift::Indent);
        }
        assert_eq!(entries, original);
    }

    #[test]
    fn outdenting_keeps_following_siblings_with_their_original_parent() {
        let mut entries = vec![
            heading(1, 0),
            heading(2, 1),
            heading(3, 2),
            item(4, true),
            heading(5, 1),
            item(6, true),
            heading(7, 0),
        ];
        shift_heading(&mut entries, 2, HeadingShift::Outdent);
        assert_eq!(ids(&entries), vec![1, 5, 6, 2, 3, 4, 7]);
        assert_eq!(
            levels(&entries),
            vec![(1, 0), (5, 1), (2, 0), (3, 1), (7, 0)]
        );
    }

    #[test]
    fn items_can_move_into_folded_groups_and_become_visible() {
        let mut entries = vec![item(1, true), heading(2, 0), item(3, true)];
        if let PlanEntry::Heading { collapsed_plan, .. } = &mut entries[1] {
            *collapsed_plan = true;
        }
        move_entry(&mut entries, 1, 2, MovePlacement::After);
        assert_eq!(ids(&entries), vec![2, 3, 1]);
        assert_eq!(shown(&entries, ListSection::Plan), vec![(2, 0), (1, 0)]);
        assert!(matches!(
            entries[0],
            PlanEntry::Heading {
                collapsed_plan: true,
                ..
            }
        ));
    }

    #[test]
    fn heading_drops_use_the_item_row_instead_of_redirecting_to_its_heading() {
        let mut entries = vec![
            heading(1, 0),
            item(2, true),
            item(3, true),
            heading(4, 0),
            item(5, true),
        ];
        move_entry(&mut entries, 4, 2, MovePlacement::Before);
        assert_eq!(ids(&entries), vec![1, 4, 2, 3, 5]);
        move_entry(&mut entries, 4, 2, MovePlacement::After);
        assert_eq!(ids(&entries), vec![1, 2, 4, 3, 5]);
    }

    #[test]
    fn vertical_movement_preserves_heading_depth_when_the_destination_allows_it() {
        let mut entries = vec![
            heading(1, 0),
            heading(2, 1),
            item(3, true),
            heading(4, 0),
            item(5, true),
        ];
        move_entry(&mut entries, 2, 5, MovePlacement::After);
        assert_eq!(ids(&entries), vec![1, 3, 4, 5, 2]);
        assert_eq!(levels(&entries), vec![(1, 0), (4, 0), (2, 1)]);
        move_entry(&mut entries, 2, 1, MovePlacement::Before);
        assert_eq!(levels(&entries), vec![(2, 0), (1, 0), (4, 0)]);
    }

    #[test]
    fn dropping_after_a_heading_does_not_skip_its_items() {
        let mut entries = vec![
            heading(1, 0),
            item(2, true),
            heading(3, 0),
            item(4, true),
            item(5, true),
        ];
        move_entry(&mut entries, 1, 3, MovePlacement::After);
        assert_eq!(ids(&entries), vec![2, 3, 1, 4, 5]);
    }

    #[test]
    fn all_move_targets_preserve_rows_and_valid_heading_levels() {
        let original = vec![
            heading(1, 0),
            item(2, true),
            heading(3, 1),
            heading(4, 2),
            item(5, true),
            heading(6, 1),
            item(7, false),
            heading(8, 0),
            item(9, true),
        ];
        let expected_ids = ids(&original);
        for dragged in &expected_ids {
            for target in &expected_ids {
                for placement in [MovePlacement::Before, MovePlacement::After] {
                    let mut entries = original.clone();
                    move_entry(&mut entries, *dragged, *target, placement);
                    let mut actual_ids = ids(&entries);
                    actual_ids.sort_unstable();
                    assert_eq!(actual_ids, expected_ids);
                    let mut normalized = entries.clone();
                    normalize_levels(&mut normalized);
                    assert_eq!(entries, normalized);
                    for entry in &entries {
                        if let PlanEntry::Item { .. } = entry {
                            assert_eq!(
                                Some(entry),
                                original.iter().find(|old| old.id() == entry.id())
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn loading_invalid_heading_levels_repairs_skips_and_excessive_depth() {
        let mut entries = vec![
            heading(1, 2),
            heading(2, 9),
            heading(3, 8),
            heading(4, 3),
            heading(5, 0),
        ];
        normalize_levels(&mut entries);
        assert_eq!(
            levels(&entries),
            vec![(1, 0), (2, 1), (3, 2), (4, 2), (5, 0)]
        );
    }

    fn fold(entries: &mut [PlanEntry], id: EntryId) {
        if let Some(PlanEntry::Heading { collapsed_plan, .. }) =
            entries.iter_mut().find(|entry| entry.id() == id)
        {
            *collapsed_plan = true;
        }
    }

    #[test]
    fn collapsed_headings_carry_hidden_contents_when_moved_between_visible_rows() {
        let mut entries = vec![
            heading(1, 0),
            item(2, true),
            heading(3, 1),
            item(4, true),
            heading(5, 0),
            item(6, true),
        ];
        fold(&mut entries, 1);
        move_entry(&mut entries, 1, 5, MovePlacement::After);
        assert_eq!(ids(&entries), vec![5, 1, 2, 3, 4, 6]);
        assert_eq!(
            shown(&entries, ListSection::Plan),
            vec![(5, 0), (1, 0), (6, 0)]
        );
        assert!(matches!(
            entries[1],
            PlanEntry::Heading {
                collapsed_plan: true,
                ..
            }
        ));
        move_entry(&mut entries, 1, 5, MovePlacement::Before);
        assert_eq!(ids(&entries), vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(
            shown(&entries, ListSection::Plan),
            vec![(1, 0), (5, 0), (6, 0)]
        );
    }

    #[test]
    fn moving_a_heading_after_a_folded_section_skips_its_hidden_rows() {
        let mut entries = vec![
            heading(1, 0),
            item(2, true),
            heading(3, 0),
            heading(4, 1),
            item(5, true),
            heading(6, 0),
        ];
        fold(&mut entries, 3);
        move_entry(&mut entries, 1, 3, MovePlacement::After);
        assert_eq!(ids(&entries), vec![2, 3, 4, 5, 1, 6]);
        assert_eq!(
            shown(&entries, ListSection::Plan),
            vec![(2, 0), (3, 0), (1, 0), (6, 0)]
        );
    }

    #[test]
    fn revealed_items_are_targets_without_exposing_the_rest_of_a_folded_section() {
        let mut entries = vec![
            item(1, true),
            item(2, true),
            heading(3, 0),
            item(4, true),
            item(5, true),
            heading(6, 0),
        ];
        fold(&mut entries, 3);
        move_entry(&mut entries, 1, 3, MovePlacement::After);
        assert_eq!(ids(&entries), vec![2, 3, 4, 5, 1, 6]);
        move_entry(&mut entries, 2, 3, MovePlacement::After);
        assert_eq!(ids(&entries), vec![3, 4, 5, 2, 1, 6]);
        assert_eq!(
            shown(&entries, ListSection::Plan),
            vec![(3, 0), (2, 0), (1, 0), (6, 0)]
        );
        move_entry(&mut entries, 2, 1, MovePlacement::After);
        assert_eq!(
            shown(&entries, ListSection::Plan),
            vec![(3, 0), (1, 0), (2, 0), (6, 0)]
        );
    }

    #[test]
    fn nested_folded_ancestors_stay_closed_when_an_item_is_revealed() {
        let mut entries = vec![
            item(1, true),
            heading(2, 0),
            heading(3, 1),
            item(4, true),
            heading(5, 2),
            item(6, true),
            heading(7, 0),
        ];
        fold(&mut entries, 2);
        fold(&mut entries, 3);
        move_entry(&mut entries, 1, 2, MovePlacement::After);
        assert_eq!(
            shown(&entries, ListSection::Plan),
            vec![(2, 0), (1, 0), (7, 0)]
        );
        assert!(matches!(
            entries[0],
            PlanEntry::Heading {
                collapsed_plan: true,
                ..
            }
        ));
        assert!(matches!(
            entries.iter().find(|entry| entry.id() == 3),
            Some(PlanEntry::Heading {
                collapsed_plan: true,
                ..
            })
        ));
    }

    #[test]
    fn hidden_rows_cannot_be_drag_sources_or_targets() {
        let mut entries = vec![heading(1, 0), item(2, true), heading(3, 0), item(4, true)];
        fold(&mut entries, 1);
        let original = entries.clone();
        move_entry(&mut entries, 2, 4, MovePlacement::After);
        move_entry(&mut entries, 4, 2, MovePlacement::After);
        assert_eq!(entries, original);
    }

    #[test]
    fn a_revealed_heading_does_not_reveal_siblings_under_its_folded_parent() {
        let mut entries = vec![
            heading(1, 0),
            heading(2, 1),
            item(3, true),
            heading(4, 1),
            item(5, true),
            heading(6, 0),
        ];
        fold(&mut entries, 1);
        fold(&mut entries, 2);
        reveal_entry(&mut entries, 2);
        assert_eq!(
            shown(&entries, ListSection::Plan),
            vec![(1, 0), (2, 1), (6, 0)]
        );
    }

    #[test]
    fn drag_order_matches_visible_rows_across_folded_and_revealed_sections() {
        for folded in 0..8 {
            for revealed in [None, Some(2), Some(3), Some(4), Some(5), Some(6)] {
                let mut original = vec![
                    heading(1, 0),
                    item(2, true),
                    heading(3, 1),
                    item(4, true),
                    heading(5, 1),
                    item(6, true),
                    heading(7, 0),
                    item(8, true),
                ];
                for (bit, id) in [1, 3, 5].iter().enumerate() {
                    if folded & (1 << bit) != 0 {
                        fold(&mut original, *id);
                    }
                }
                if let Some(id) = revealed {
                    reveal_entry(&mut original, id);
                }
                let before: Vec<_> = shown(&original, ListSection::Plan)
                    .into_iter()
                    .map(|(id, _)| id)
                    .collect();
                for dragged in &before {
                    for target in &before {
                        for placement in [MovePlacement::Before, MovePlacement::After] {
                            let mut expected = before.clone();
                            if dragged != target {
                                expected.retain(|id| id != dragged);
                                let destination =
                                    expected.iter().position(|id| id == target).unwrap()
                                        + usize::from(placement == MovePlacement::After);
                                expected.insert(destination, *dragged);
                            }
                            let mut entries = original.clone();
                            move_entry(&mut entries, *dragged, *target, placement);
                            let after: Vec<_> = shown(&entries, ListSection::Plan)
                                .into_iter()
                                .map(|(id, _)| id)
                                .collect();
                            assert_eq!(after, expected, "folded={folded}, revealed={revealed:?}, dragged={dragged}, target={target}, placement={placement:?}");
                        }
                    }
                }
            }
        }
    }
}
