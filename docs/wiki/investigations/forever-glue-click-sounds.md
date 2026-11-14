# Forever Glue click SoundKits

VERIFIED, CAUSE: Native UI clicks used a generated sine tone instead of the SoundKits called by Forever Glue FrameXML.

VERIFIED, CODE: The pointer-down queue now carries a resolved `UiSoundKit`; `NativeSound/UiSoundKits` loads the Ogg and applies `VolumeFloat × master_volume × effects_volume`. The sine generator and playback API are removed. The implementation lives in [`RegistryUi`](../../../godot/rust/src/ui/mod.rs), [`UiSoundKit`](../../../godot/core/src/ui_sound_kits.rs), and [native playback](../../../godot/rust/src/sound_ui_kits.rs).

## Source callbacks

VERIFIED, FRAMEXML: The cached Forever callbacks below name these SoundKits. `SoundKitConstants.lua` defines the IDs at lines 4–21 and 48–51.

| Source callback | SoundKit |
|---|---|
| `CharacterSelect.lua:906,912` — Enter World | `GS_CHARACTER_SELECTION_ENTER_WORLD` 809 |
| `CharacterSelect.lua:850,1200` — Create new character | `GS_CHARACTER_SELECTION_CREATE_NEW` 813 |
| `CharacterSelect.lua:973`; `CharacterSelectUtil.lua:70,78` — Delete / change realm | `GS_CHARACTER_SELECTION_DEL_CHARACTER` 810 |
| `CharacterSelect.lua:948` — Exit | `GS_CHARACTER_SELECTION_EXIT` 812 |
| `CharacterSelect.lua:959,964,1033` — Account options / support | `GS_CHARACTER_SELECTION_ACCT_OPTIONS` 811 |
| `CharacterSelectUtil.lua:33` — Select character | `GS_CHARACTER_CREATION_CLASS` 814 |
| `CharacterSelectNavBar.lua:87` — Glue navigation | `GS_TITLE_OPTIONS` 778 |
| `RealmList.xml:367,379` — Cancel / Okay | `GS_LOGIN_CHANGE_REALM_CANCEL` 807 / `GS_LOGIN_CHANGE_REALM_OK` 805 |
| `CharacterSelectUI.lua:788,867` — Delete dialog cancel / confirm | `GS_TITLE_OPTION_EXIT` 799 / `GS_TITLE_OPTION_OK` 798 |
| `UIButtonTemplate.lua:13` — Default button | `IG_MAINMENU_OPTION_CHECKBOX_ON` 856 |
| `Blizzard_CharacterCreate.lua:858,861` — Next/customize mode | `GS_CHARACTER_SELECTION_CREATE_NEW` 813 |
| `Blizzard_CharacterCreate.lua:621,871,1091,1234,1290,2315` — Cancel / create / class-race-spec / random name | 819 / 818 / 814 / 817 |

## Readable SoundKit rows

VERIFIED, PARTIAL PARSE: The local CASC root for active `wowf` build 1.60.1.70938 resolves `SoundKit` FDID 1237434 and `SoundKitEntry` FDID 1237435. Their WDC5 header label is `WOWSTATIC_1_60_1_70399`; the extracted table bytes do not match the active root's full-file content keys because encrypted sections were zero-filled.

VERIFIED, PARTIAL PARSE: The exporter decoded 23,409 `SoundKit` rows and 91,287 `SoundKitEntry` rows. It dropped 105 and 560 rows from unavailable TACT-key sections. Each selected row below was present in a readable section and has one Entry with `Frequency=1` and `Volume=1`.

| SoundKit | `VolumeFloat` | `SoundKitEntry.FileDataID` | Use |
|---:|---:|---:|---|
| 778 | 0.39810717 | 6698549 | Navigation |
| 798 / 799 | 0.75 | 567407 | Delete confirm / cancel |
| 805 / 807 | 0.75 | 567407 | Realm Okay / Cancel |
| 809 | 0.5011872 | 6698545 | Enter World |
| 810 / 812 / 813 / 819 | 0.31622776 | 6698565 | Delete / Exit / Create / Character-create cancel |
| 811 / 814 / 817 | 0.75 | 567407 | Account options / select / random name |
| 818 | 0.7498942 | 567522 | Character creation |
| 856 / 861 | 0.5 | 567407 | Default / rotate |

INFERRED, ROW PROVENANCE: The selected mappings come from readable rows in the table FIDs resolved by the active root, but the extracted files fail full-file content-key checks. Do not claim that the whole `.70938` tables are authenticated or that these rows were regenerated from `.70205`.

UNVERIFIED: The unavailable encrypted rows could not be compared with a complete table export for active build 1.60.1.70938. The requested `.70205` SoundKit tables are not present locally.

## Ogg receipts

VERIFIED, ASSET BYTES: The five staged Oggs (567407, 567522, 6698545, 6698549, 6698565) match their content keys in the active `wowf` 1.60.1.70938 root. The receipt rows include the exact size, encoding key, content key, SHA-256 and build key.

VERIFIED, DRY RUN: `lead-publish-raw.py --dry-run` re-extracted all five under `WOW_PRODUCT=wowf`, matched each staged file, and reported three new files of five with no writes. Nothing was published.

VERIFIED, STAGING: The raw-repair files, `raw-repairs.json`, `closure-extract.jsonl`, root audit and selected DB2 rows are under [`data/diagnostics/forever-enter-world-sound-2026-11-13`](../../../data/diagnostics/forever-enter-world-sound-2026-11-13/).

UNVERIFIED, RUNTIME: FDIDs 6698545, 6698549 and 6698565 remain `.dat` files in the runtime data directory. The client expects `.ogg`, so those kits cannot play until the lead publisher installs the staged repairs. No synthesized fallback remains.

## See Also

- [[sound]] — native SoundKit playback and channel ownership
- [Glue/menu fidelity spec](../../specs/glue-menu-fidelity.md) — user-facing behavior contract
