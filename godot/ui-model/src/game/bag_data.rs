use shared::item_data::ItemDefinitionSource;
use std::collections::BTreeMap;

use shared::protocol::{
    BagContents, DestroyItem, EquipItem, EquipmentSlot, EquipmentSnapshot, InventoryDelta,
    InventorySnapshot, ItemDurability, ItemLocation, ItemStack, SplitItem, SwapItem, UseItem,
};

/// Texture FDIDs for bag frames and slots.
pub mod textures {
    /// Backpack background texture.
    pub const BACKPACK_BG: u32 = 130981;
    /// Backpack button icon.
    pub const BACKPACK_BUTTON: u32 = 130716;
    /// Container frame background: 1×4 grid.
    pub const BAG_BG_1X4: u32 = 130986;
    /// Container frame background: 2×4 grid.
    pub const BAG_BG_2X4: u32 = 130990;
    /// Container frame background: 3×4 grid.
    pub const BAG_BG_3X4: u32 = 130994;
    /// Container frame background: 4×4 grid.
    pub const BAG_BG_4X4: u32 = 130998;
    /// Default bag icon (small pouch).
    pub const BAG_ICON_DEFAULT: u32 = 133622;
    /// Medium bag icon.
    pub const BAG_ICON_MEDIUM: u32 = 133625;
}

/// Returns the appropriate container background FDID for a given row count.
pub fn bag_background_for_rows(rows: usize) -> u32 {
    match rows {
        0 | 1 => textures::BAG_BG_1X4,
        2 => textures::BAG_BG_2X4,
        3 => textures::BAG_BG_3X4,
        _ => textures::BAG_BG_4X4,
    }
}

/// Retail `Enum.ItemQuality` (ItemQualitiesDocumentation.lua).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ItemQuality {
    Poor,
    #[default]
    Common,
    Uncommon,
    Rare,
    Epic,
    Legendary,
    Artifact,
    Heirloom,
}

impl ItemQuality {
    pub fn from_id(id: u8) -> Self {
        match id {
            0 => Self::Poor,
            2 => Self::Uncommon,
            3 => Self::Rare,
            4 => Self::Epic,
            5 => Self::Legendary,
            6 => Self::Artifact,
            7 | 8 => Self::Heirloom,
            _ => Self::Common,
        }
    }

    pub fn id(self) -> u8 {
        self as u8
    }

    /// `BAG_ITEM_QUALITY_COLORS` (ColorConstants.lua:21-30) from GlobalColor: the
    /// `WhiteIconFrame` tint of a bag slot; Poor has none.
    pub fn border_color(self) -> &'static str {
        match self {
            Self::Poor => "",
            Self::Common => "0.66,0.66,0.66,1.0",
            Self::Uncommon => "0.08,0.7,0.0,1.0",
            Self::Rare => "0.0,0.57,0.95,1.0",
            Self::Epic => "0.78,0.27,0.98,1.0",
            Self::Legendary => "1.0,0.5,0.0,1.0",
            Self::Artifact => "0.9,0.8,0.5,1.0",
            Self::Heirloom => "0.0,0.8,1.0,1.0",
        }
    }

    pub fn has_visible_border(self) -> bool {
        !self.border_color().is_empty()
    }
}

/// Contents of a single inventory slot.
#[derive(Clone, Debug, PartialEq)]
pub struct InventorySlot {
    /// Icon texture FDID (0 = empty slot).
    pub icon_fdid: u32,
    /// Stack count (0 or 1 = hide count display).
    pub count: u32,
    /// Item quality for border color.
    pub quality: ItemQuality,
    /// Item name (for tooltips).
    pub name: String,
    /// Server item instance (0 = none); what selling sends.
    pub item_guid: u64,
    pub item_id: u32,
    pub definition_source: ItemDefinitionSource,
    pub soulbound: bool,
    pub durability: Option<ItemDurability>,
    pub crafting_origin: Option<shared::protocol::CraftingOrigin>,
}

impl Default for InventorySlot {
    fn default() -> Self {
        Self {
            icon_fdid: 0,
            count: 0,
            quality: ItemQuality::default(),
            name: String::new(),
            item_guid: 0,
            item_id: 0,
            definition_source: ItemDefinitionSource::Retail,
            soulbound: false,
            durability: None,
            crafting_origin: None,
        }
    }
}

impl InventorySlot {
    pub fn is_empty(&self) -> bool {
        self.icon_fdid == 0
    }
}

/// A server stack shown in a bag or equipment slot. Source and ID select the
/// local definition; name, quality and icon never cross catalog namespaces.
pub fn stack_slot(stack: &ItemStack) -> InventorySlot {
    stack_slot_in_catalog(
        stack,
        crate::item_catalog::item_catalog_for(stack.definition_source),
    )
}

pub fn stack_slot_in_catalog(
    stack: &ItemStack,
    catalog: Option<&crate::item_catalog::ItemCatalog>,
) -> InventorySlot {
    with_catalog_item_data(
        InventorySlot {
            count: stack.count,
            item_guid: stack.item_guid,
            item_id: stack.item_id,
            definition_source: stack.definition_source,
            soulbound: stack.soulbound,
            durability: stack.durability,
            crafting_origin: stack.crafting_origin,
            ..Default::default()
        },
        catalog,
    )
}

/// `slot` with its local icon, quality and name. The compact icon index resolves at once;
/// name and quality wait for `InventoryState::refresh_item_data`.
fn with_item_data(slot: InventorySlot) -> InventorySlot {
    let catalog = crate::item_catalog::item_catalog_for(slot.definition_source);
    with_catalog_item_data(slot, catalog)
}

pub fn with_catalog_item_data(
    slot: InventorySlot,
    catalog: Option<&crate::item_catalog::ItemCatalog>,
) -> InventorySlot {
    let entry = catalog.and_then(|catalog| catalog.get(slot.item_id));
    let icon_fdid = catalog
        .and_then(|catalog| catalog.icon_fdid(slot.item_id))
        .or_else(|| crate::item_icons::item_icon_fdid_for(slot.definition_source, slot.item_id))
        .unwrap_or(UNKNOWN_ICON_FDID);
    InventorySlot {
        icon_fdid,
        quality: entry.map_or(ItemQuality::Common, |entry| {
            ItemQuality::from_id(entry.quality)
        }),
        name: entry.map(|entry| entry.name.clone()).unwrap_or_default(),
        ..slot
    }
}

/// `INV_Misc_QuestionMark`, Retail's icon for an item without one.
const UNKNOWN_ICON_FDID: u32 = 134_400;

/// A bag in the player's inventory.
#[derive(Clone, Debug, PartialEq)]
pub struct BagInfo {
    /// Bag index (0 = backpack, 1–4 = equipped bags).
    pub index: usize,
    /// Display name (e.g. "Backpack", "Mooncloth Bag").
    pub name: String,
    /// Total slot capacity.
    pub size: usize,
    /// Bag icon FDID.
    pub icon_fdid: u32,
}

/// A bag or equipment request for the server (`InventoryChannel`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InventoryRequest {
    Swap(SwapItem),
    Equip(EquipItem),
    Split(SplitItem),
    Destroy(DestroyItem),
    Use(UseItem),
}

/// `C_Container.UseContainerItem`: select the opcode from resolved item metadata.
pub fn container_item_request(
    location: ItemLocation,
    definition: Result<&crate::item_catalog::ItemCatalogEntry, String>,
) -> Result<InventoryRequest, String> {
    let can_equip = definition?.inventory_type != 0;
    Ok(if can_equip {
        InventoryRequest::Equip(EquipItem { from: location })
    } else {
        InventoryRequest::Use(UseItem {
            location,
            target: None,
        })
    })
}

/// Fishing poles: Retail profession tools (ItemSubClass class 19 "Profession", subclass 9
/// "Fishing", build 12.1.5.70448) and the older weapon subclass (class 2, subclass 20
/// "Fishing Poles").
const FISHING_POLES: [(u8, u8); 2] = [(19, 9), (2, 20)];

/// A survivor's `UseContainerItem` (game-server `docs/specs/survival-mode.md` 14): it
/// fishes with the rod in its bags, so a fishing pole is used rather than equipped; any
/// other item as [`container_item_request`].
pub fn survival_container_item_request(
    location: ItemLocation,
    definition: Result<&crate::item_catalog::ItemCatalogEntry, String>,
) -> Result<InventoryRequest, String> {
    let definition = definition?;
    if FISHING_POLES.contains(&(definition.class_id, definition.subclass_id)) {
        return Ok(InventoryRequest::Use(UseItem {
            location,
            target: None,
        }));
    }
    container_item_request(location, Ok(definition))
}

#[cfg(test)]
mod container_use_tests {
    use super::*;
    use crate::item_catalog::ItemCatalogEntry;

    #[test]
    fn container_use_does_not_cast_an_unresolved_weapon_before_equipping_it() {
        let location = ItemLocation::Bag { bag: 0, slot: 2 };
        let loading = "Retail item 2850: catalog still loading".to_owned();
        assert_eq!(
            container_item_request(location, Err(loading.clone())),
            Err(loading)
        );
        let sword = ItemCatalogEntry {
            inventory_type: 21,
            ..Default::default()
        };
        assert_eq!(
            container_item_request(location, Ok(&sword)),
            Ok(InventoryRequest::Equip(EquipItem { from: location }))
        );
        let hearthstone = ItemCatalogEntry::default();
        assert_eq!(
            container_item_request(location, Ok(&hearthstone)),
            Ok(InventoryRequest::Use(UseItem {
                location,
                target: None
            }))
        );
    }

    #[test]
    fn a_survivor_uses_its_fishing_pole_where_a_player_equips_it() {
        let location = ItemLocation::Bag { bag: 0, slot: 5 };
        // Fishing Pole 6256 in Item.csv 12.1.5.70448: a profession tool (InventoryType 29).
        let pole = ItemCatalogEntry {
            class_id: 19,
            subclass_id: 9,
            inventory_type: 29,
            ..Default::default()
        };
        let weapon_pole = ItemCatalogEntry {
            class_id: 2,
            subclass_id: 20,
            inventory_type: 17,
            ..Default::default()
        };
        let sword = ItemCatalogEntry {
            class_id: 2,
            subclass_id: 7,
            inventory_type: 13,
            ..Default::default()
        };
        let used = InventoryRequest::Use(UseItem {
            location,
            target: None,
        });
        let equipped = InventoryRequest::Equip(EquipItem { from: location });
        assert_eq!(
            survival_container_item_request(location, Ok(&pole)),
            Ok(used.clone())
        );
        assert_eq!(
            survival_container_item_request(location, Ok(&weapon_pole)),
            Ok(used)
        );
        assert_eq!(
            container_item_request(location, Ok(&pole)),
            Ok(equipped.clone())
        );
        assert_eq!(
            survival_container_item_request(location, Ok(&sword)),
            Ok(equipped)
        );
        let loading = "Retail item 6256: catalog still loading".to_owned();
        assert_eq!(
            survival_container_item_request(location, Err(loading.clone())),
            Err(loading)
        );
    }
}

/// Runtime inventory state for all bags and the equipped items.
#[derive(Clone, Debug, PartialEq)]
pub struct InventoryState {
    pub bags: Vec<BagInfo>,
    /// Slots indexed by `[bag_index][slot_index]`.
    pub slots: Vec<Vec<InventorySlot>>,
    /// Occupied equipment slots (`EquipmentSnapshot` and deltas).
    pub equipment: BTreeMap<EquipmentSlot, InventorySlot>,
    /// Character bank projection for the shared cursor, indexed by [tab][slot].
    pub bank_slots: Vec<Vec<InventorySlot>>,
    /// The last contents of each bank, kept while the bank frame is closed:
    /// crafting counts their reagents.
    pub known_banks: Vec<shared::protocol::BankContents>,
}

impl Default for InventoryState {
    fn default() -> Self {
        let backpack = BagInfo {
            index: 0,
            name: "Backpack".into(),
            size: 16,
            icon_fdid: 0,
        };
        Self {
            bags: vec![backpack],
            slots: vec![vec![InventorySlot::default(); 16]],
            equipment: BTreeMap::new(),
            bank_slots: Vec::new(),
            known_banks: Vec::new(),
        }
    }
}

impl InventoryState {
    pub fn bag_slot_count(&self, bag_index: usize) -> usize {
        self.slots.get(bag_index).map_or(0, |s| s.len())
    }

    pub fn slot(&self, bag_index: usize, slot_index: usize) -> Option<&InventorySlot> {
        self.slots.get(bag_index)?.get(slot_index)
    }

    pub fn equipped(&self, slot: EquipmentSlot) -> Option<&InventorySlot> {
        self.equipment.get(&slot)
    }

    /// The item at a bag or equipment location; `None` when it is empty.
    pub fn item_at(&self, location: ItemLocation) -> Option<&InventorySlot> {
        match location {
            ItemLocation::Bag { bag, slot } => self.slot(usize::from(bag), usize::from(slot)),
            ItemLocation::Equipment(slot) => self.equipped(slot),
            ItemLocation::Bank { tab, slot } => self
                .bank_slots
                .get(usize::from(tab))?
                .get(usize::from(slot)),
        }
        .filter(|item| !item.is_empty())
    }

    /// The first bag slot, in bag order, holding `item_id`.
    pub fn find_in_bags(&self, item_id: u32) -> Option<ItemLocation> {
        self.slots.iter().enumerate().find_map(|(bag, slots)| {
            let slot = slots
                .iter()
                .position(|item| !item.is_empty() && item.item_id == item_id)?;
            Some(ItemLocation::Bag {
                bag: u8::try_from(bag).ok()?,
                slot: u8::try_from(slot).ok()?,
            })
        })
    }

    /// Remember `contents`; character bank stacks are also projected for the
    /// shared item cursor.
    pub fn apply_bank_contents(&mut self, contents: &shared::protocol::BankContents) {
        self.known_banks.retain(|known| known.bank != contents.bank);
        self.known_banks.push(contents.clone());
        if contents.bank != shared::protocol::BankType::Character {
            return;
        }
        self.bank_slots = contents
            .tabs
            .iter()
            .map(|tab| {
                tab.slots
                    .iter()
                    .map(|item| item.as_ref().map(stack_slot).unwrap_or_default())
                    .collect()
            })
            .collect();
    }

    /// Retail-source reagents in the bags and known banks (Retail
    /// `ItemUtil.GetCraftingReagentCount`), by item id.
    pub fn crafting_reagent_counts(&self) -> BTreeMap<u32, u32> {
        let banks: Vec<_> = self.known_banks.iter().collect();
        crate::professions_reagent_counts::crafting_reagent_counts(&self.slots, &banks)
    }

    pub fn total_free_slots(&self) -> usize {
        self.slots
            .iter()
            .flat_map(|bag| bag.iter())
            .filter(|s| s.is_empty())
            .count()
    }

    pub fn total_slots(&self) -> usize {
        self.slots.iter().map(|bag| bag.len()).sum()
    }

    /// Set an item in a specific bag slot (from server update).
    pub fn set_item(&mut self, bag_index: usize, slot_index: usize, item: InventorySlot) {
        if let Some(bag) = self.slots.get_mut(bag_index)
            && let Some(slot) = bag.get_mut(slot_index)
        {
            *slot = item;
        }
    }

    /// Clear a bag slot (item removed, sold, moved, etc.).
    pub fn clear_slot(&mut self, bag_index: usize, slot_index: usize) {
        self.set_item(bag_index, slot_index, InventorySlot::default());
    }

    /// Add a new bag to the inventory (e.g. equipping a bag item).
    pub fn add_bag(&mut self, info: BagInfo) {
        let size = info.size;
        self.bags.push(info);
        self.slots.push(vec![InventorySlot::default(); size]);
    }

    /// Find the first empty slot across all bags. Returns (bag_index, slot_index).
    pub fn first_empty_slot(&self) -> Option<(usize, usize)> {
        for (bi, bag) in self.slots.iter().enumerate() {
            for (si, slot) in bag.iter().enumerate() {
                if slot.is_empty() {
                    return Some((bi, si));
                }
            }
        }
        None
    }

    /// Count of a specific item by name across all bags.
    pub fn count_item(&self, name: &str) -> u32 {
        self.slots
            .iter()
            .flat_map(|bag| bag.iter())
            .filter(|s| s.name == name)
            .map(|s| s.count.max(1))
            .sum()
    }

    /// The server's `InventorySnapshot`: bag sizes and every item. Bags of size 0
    /// (no container support on the server) are left out.
    pub fn apply_snapshot(&mut self, snapshot: &InventorySnapshot) {
        let bags: Vec<&BagContents> = snapshot.bags.iter().filter(|bag| bag.size > 0).collect();
        self.bags = bags
            .iter()
            .map(|bag| BagInfo {
                index: usize::from(bag.bag),
                name: if bag.bag == 0 {
                    "Backpack".into()
                } else {
                    format!("Bag {}", bag.bag)
                },
                size: usize::from(bag.size),
                icon_fdid: 0,
            })
            .collect();
        let slot_bags = bags
            .iter()
            .map(|bag| usize::from(bag.bag))
            .max()
            .map_or(0, |max| max + 1);
        self.slots = vec![Vec::new(); slot_bags];
        for bag in &bags {
            self.slots[usize::from(bag.bag)] =
                vec![InventorySlot::default(); usize::from(bag.size)];
            for entry in &bag.items {
                self.set_item(
                    usize::from(bag.bag),
                    usize::from(entry.slot),
                    stack_slot(&entry.item),
                );
            }
        }
    }

    /// The server's `EquipmentSnapshot`: every occupied equipment slot.
    pub fn apply_equipment_snapshot(&mut self, snapshot: &EquipmentSnapshot) {
        self.equipment = snapshot
            .items
            .iter()
            .map(|entry| (entry.slot, stack_slot(&entry.item)))
            .collect();
    }

    /// The server's `InventoryDelta`: bag and equipment locations that changed.
    pub fn apply_delta(&mut self, delta: &InventoryDelta) {
        for change in &delta.changes {
            let item = change.item.as_ref().map(stack_slot);
            match change.location {
                ItemLocation::Bag { bag, slot } => {
                    self.set_item(
                        usize::from(bag),
                        usize::from(slot),
                        item.unwrap_or_default(),
                    );
                }
                ItemLocation::Bank { tab, slot } => {
                    if let Some(cell) = self
                        .bank_slots
                        .get_mut(usize::from(tab))
                        .and_then(|tab| tab.get_mut(usize::from(slot)))
                    {
                        *cell = item.unwrap_or_default();
                    }
                }
                ItemLocation::Equipment(slot) => match item {
                    Some(item) => {
                        self.equipment.insert(slot, item);
                    }
                    None => {
                        self.equipment.remove(&slot);
                    }
                },
            }
        }
    }

    /// Resolve again every item's icon, quality and name: items that arrived while the
    /// item catalog loaded get their data once it is loaded (`GET_ITEM_INFO_RECEIVED`).
    pub fn refresh_item_data(&mut self) {
        let items = self.slots.iter_mut().flatten();
        for slot in items
            .chain(self.equipment.values_mut())
            .chain(self.bank_slots.iter_mut().flatten())
        {
            if slot.item_id != 0 {
                *slot = with_item_data(std::mem::take(slot));
            }
        }
    }

    /// Replace the entire inventory (bulk sync from server).
    pub fn replace_all(&mut self, bags: Vec<BagInfo>, slots: Vec<Vec<InventorySlot>>) {
        self.bags = bags;
        self.slots = slots;
    }
}

#[cfg(test)]
#[path = "bag_data_tests/mod.rs"]
mod tests;
