//! Retail `MaskTexture` templates a texture element declares with `mask: IconMask::…`.
//! The template owns the mask, as in Retail XML; the native host composes every texture
//! that declares one, whatever its frame name.

use std::fmt;
use std::str::FromStr;

use ui_toolkit::widget_def::{Attr, Element, WidgetChild};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconMask {
    /// `CircleMask` `TempPortraitAlphaMask` (FDID 130924) over the whole texture:
    /// `PortraitFrameBaseTemplate` (SharedUIPanelTemplates.xml:564-574),
    /// `CircularItemButtonTemplate` (ItemButtonTemplate.xml:5-21) and the character-create
    /// race/class buttons' `RingedMaskedButtonTemplate` (RingedFrameTemplate.xml:51).
    Circle,
    /// `CircularGiantItemButtonTemplate`: 46px icon, 42px `CircleMask` inset 2
    /// (ItemButtonTemplate.xml:23-41).
    CircularGiantItem,
    /// `GroupFinderGroupButtonTemplate`: 66px icon, 62px `CircleMask` inset 2 (PVEFrame.xml:38).
    GroupFinderButton,
    /// Product `IconMask` `UI-HUD-ActionBar-IconFrame-Mask`, 32px icon in its 48px mask
    /// (Blizzard_PerksProgramElements.xml:253).
    PerksProduct,
    /// `FrozenProductContainer`: 64px icon in the 95px action-bar icon mask.
    PerksFrozen,
    /// Cart item `IconMask` `perks-border-square-gold-mask` (Blizzard_PerksProgramElements.xml:681).
    PerksCartItem,
    /// Forever `LargeSideTabButtonTemplate` `common-sidetab-mask` (wowforever
    /// SharedUIPanelTemplates.xml:1009-1050).
    SideTab,
    /// Forever chat header glyphs: white masks the vertex colour tints (`flare_glyph_mask`).
    ForeverGlyph,
    /// `iconMask = "talents-node-circle-mask"` (Blizzard_TalentButtonArt.lua:24).
    TalentCircle,
    /// Choice node `talents-node-choice-mask` (Blizzard_TalentButtonSelect.xml:30).
    TalentChoice,
    /// `IconSplitMask` `talents-node-choice-mask-half` (Blizzard_TalentButtonSelect.xml:20).
    TalentChoiceLeft,
    /// `Icon2Mask` `talents-node-choice-mask` rotated 180 (Blizzard_TalentButtonSelect.xml:30).
    TalentChoiceRight,
    /// `iconMask = "talents-node-choiceflyout-mask"` (Blizzard_TalentButtonArt.lua:82).
    TalentChoiceFlyout,
    /// `RenownLevelTemplate` `ui-journeys-delve-rewardicon-ring-mask`
    /// (RewardTrackTemplates.xml:44, RewardTrackTemplates.lua:374).
    JourneyRing,
    /// `RenownLevelTemplate` `ui-journeys-delve-rewardicon-square-mask`
    /// (RewardTrackTemplates.xml:44, RewardTrackTemplates.lua:374).
    JourneySquare,
    /// `JourneyProgressRewardCardTemplate`: 45px icon in a 40px `talents-node-choice-mask`
    /// (Blizzard_Journeys.xml:282).
    JourneyReward,
    /// Forever `ColoredProgressBarTemplate` `Mask`: `common-stat-bar-Mask` at atlas height,
    /// anchored LEFT/RIGHT of the bar (wowforever Camelot/ProgressBars/ColoredProgressBar.xml:
    /// 24-32). The masked Fill is a child of its bar frame, whose size the mask spans.
    ForeverStatBar,
}

impl IconMask {
    pub const ALL: [Self; 17] = [
        Self::Circle,
        Self::CircularGiantItem,
        Self::GroupFinderButton,
        Self::PerksProduct,
        Self::PerksFrozen,
        Self::PerksCartItem,
        Self::SideTab,
        Self::ForeverGlyph,
        Self::TalentCircle,
        Self::TalentChoice,
        Self::TalentChoiceLeft,
        Self::TalentChoiceRight,
        Self::TalentChoiceFlyout,
        Self::JourneyRing,
        Self::JourneySquare,
        Self::JourneyReward,
        Self::ForeverStatBar,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Circle => "Circle",
            Self::CircularGiantItem => "CircularGiantItem",
            Self::GroupFinderButton => "GroupFinderButton",
            Self::PerksProduct => "PerksProduct",
            Self::PerksFrozen => "PerksFrozen",
            Self::PerksCartItem => "PerksCartItem",
            Self::SideTab => "SideTab",
            Self::ForeverGlyph => "ForeverGlyph",
            Self::TalentCircle => "TalentCircle",
            Self::TalentChoice => "TalentChoice",
            Self::TalentChoiceLeft => "TalentChoiceLeft",
            Self::TalentChoiceRight => "TalentChoiceRight",
            Self::TalentChoiceFlyout => "TalentChoiceFlyout",
            Self::JourneyRing => "JourneyRing",
            Self::JourneySquare => "JourneySquare",
            Self::JourneyReward => "JourneyReward",
            Self::ForeverStatBar => "ForeverStatBar",
        }
    }
}

/// The one texture a shared art helper built, clipped by its template's `mask`.
pub fn masked(mut element: Element, mask: IconMask) -> Element {
    let [WidgetChild::Widget(texture)] = element.as_mut_slice() else {
        panic!("{mask} masks exactly one texture element");
    };
    assert_eq!(texture.tag, "Texture", "{mask} masks a texture element");
    texture
        .attrs
        .push(Attr::new_static("mask", mask.to_string()));
    element
}

impl fmt::Display for IconMask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for IconMask {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|mask| mask.as_str() == name)
            .ok_or_else(|| format!("unknown icon mask {name:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::IconMask;

    #[test]
    fn every_mask_round_trips_through_its_attribute_value() {
        for mask in IconMask::ALL {
            assert_eq!(mask.to_string().parse::<IconMask>(), Ok(mask));
        }
        assert!("Round".parse::<IconMask>().is_err());
    }
}
