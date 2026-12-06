use shared::components::{EquipmentAppearance, EquipmentVisualSlot, EquippedAppearanceEntry};

/// Retail PerksTryOn clears both hand slots for two-handed weapons, including ranged.
fn is_two_hand(inventory_type: u8) -> bool {
    matches!(inventory_type, 15 | 17 | 25 | 26)
}

fn is_hand_slot(slot: EquipmentVisualSlot) -> bool {
    matches!(
        slot,
        EquipmentVisualSlot::MainHand | EquipmentVisualSlot::OffHand
    )
}

pub(super) fn try_on_preview_item(
    equipment: &mut EquipmentAppearance,
    item: EquippedAppearanceEntry,
) {
    let two_hand = is_two_hand(item.inventory_type);
    equipment
        .entries
        .retain(|entry| entry.slot != item.slot && !(two_hand && is_hand_slot(entry.slot)));
    equipment.entries.push(item);
}

/// SetSheathed's hidden argument suppresses the player's weapons, not their armor.
pub(super) fn hide_preview_weapons(equipment: &mut EquipmentAppearance) {
    equipment
        .entries
        .retain(|entry| !is_hand_slot(entry.slot) && entry.slot != EquipmentVisualSlot::Ranged);
}

#[cfg(test)]
mod tests {
    use super::*;
    use EquipmentVisualSlot::*;

    fn entry(
        slot: EquipmentVisualSlot,
        item_id: u32,
        inventory_type: u8,
    ) -> EquippedAppearanceEntry {
        EquippedAppearanceEntry {
            slot,
            item_id: Some(item_id),
            definition_source: Some(shared::item_data::ItemDefinitionSource::Retail),
            display_info_id: None,
            inventory_type,
            hidden: false,
        }
    }

    #[test]
    fn hidden_weapon_preview_keeps_back_cosmetic_and_armor() {
        let armor = entry(Chest, 187748, 5);
        let bow = entry(Back, 212369, 16);
        let mut equipment = EquipmentAppearance {
            entries: vec![
                entry(MainHand, 25, 13),
                entry(OffHand, 2362, 14),
                entry(Ranged, 156940, 26),
                armor.clone(),
                bow.clone(),
            ],
        };
        hide_preview_weapons(&mut equipment);
        assert_eq!(equipment.entries, [armor, bow]);
    }

    #[test]
    fn two_hand_preview_replaces_existing_weapons_but_preserves_armor() {
        let armor = entry(Chest, 187748, 5);
        let original = EquipmentAppearance {
            entries: vec![
                entry(MainHand, 25, 13),
                entry(OffHand, 2362, 14),
                armor.clone(),
            ],
        };
        for (id, inventory_type) in [(212375, 15), (35, 17), (29028, 25), (156940, 26)] {
            let item = entry(MainHand, id, inventory_type);
            let mut preview = original.clone();
            try_on_preview_item(&mut preview, item.clone());
            assert_eq!(preview.entries, [armor.clone(), item]);
        }
        let mut preview = original.clone();
        let back = entry(Back, 212369, 16);
        try_on_preview_item(&mut preview, back.clone());
        assert_eq!(preview.entries, [original.entries, vec![back]].concat());
    }
}
