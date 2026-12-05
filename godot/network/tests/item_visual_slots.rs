use shared::protocol::EquipmentSlot;
use std::collections::BTreeMap;

/// Emit and validate the census's generated inventory-type classification.
#[test]
fn closure_item_visual_slots_match_native_policy() {
    let native: BTreeMap<u8, bool> = (0..=u8::MAX)
        .filter_map(|inventory_type| {
            let slots = EquipmentSlot::for_inventory_type(inventory_type);
            // Retail InventoryType 0 explicitly means non-equipment. Other
            // unmapped types have no supported native classification.
            (inventory_type == 0 || !slots.is_empty()).then(|| {
                (
                    inventory_type,
                    slots.iter().any(|slot| slot.visual_slot().is_some()),
                )
            })
        })
        .collect();
    println!("{}", serde_json::to_string_pretty(&native).unwrap());
    let tracked: BTreeMap<u8, bool> = serde_json::from_str(include_str!(
        "../../../scripts/closure_item_visual_slots.json"
    ))
    .expect("generated inventory-type table");
    assert_eq!(
        tracked, native,
        "regenerate the census table from this test"
    );
}
