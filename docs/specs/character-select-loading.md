# Character-select loading

Native character selection prepares its campsite and selected character before revealing the roster screen. Host: `godot/rust/src/character_select.rs` and `lib.rs`. [Preparation measurements](../wiki/investigations/world-entry-stalls.md).

## What it must do

- [x] Cover selected-character preparation until the full campsite and character are ready. A regular roster transition uses the loading screen; saved-token startup uses its character-select glue view instead. Never reveal a sky-only roster frame.
- [x] Report Loading to automation while the selected scene is preparing; CharSelect means the scene can be revealed.
- [x] With a saved token, use the same full-size backdrop as manual Login through Connecting and Retrieving. Keep it centered with a uniform crop to fill the window. Do not use the camp-card thumbnail or show the login form. Reveal the live campsite only with the prepared roster.
- [x] Show **Connecting** during token authentication, then **Retrieving character list** while the roster and selected scene become ready. Enable the populated roster on readiness, not after a timer. Neither a slow reply nor a transport error opens the login form.
- [x] On token rejection, clear the rejected token and show the login form with the existing server error. Account logout (Back from character select) clears the saved token and opens the login form. Launcher Change Account is unchanged. [Game Menu Log Out](logout.md) is a separate in-world action and still returns to the roster.
- [x] Reveal only after the selected model, requested terrain, sky and selected campsite-object drawables are attached. Log preparation errors and keep them visible on the preparation surface; failure never reveals an incomplete scene.
- [x] Keep empty-roster creation available; it must not await a nonexistent selected model.
- [x] Reuse loaded player outfit catalogs across selection and world entry, with isolated data-root/product namespaces. Prepare the default Retail namespace from client start instead of importing CSV rows on the selection critical path.

## How it works

- [Character preparation and profiling](../wiki/investigations/world-entry-stalls.md#character-select-and-enter-world-loads--2026-10-01).
- [Authentication](../authentication.md#login) and [loading artwork investigation](../wiki/investigations/loading-art-stretch.md). Retail references: `Blizzard_GlueParent/Mainline/GlueParent.lua` (`GlueParent_UpdateDialogs`), `Blizzard_StaticPopup_Glue/GlueDialogDefs.lua` (`CANCEL`, `RETRIEVING_CHARACTER_LIST`), and `Blizzard_GlueXML/Mainline/CharacterSelect.lua` (`CharacterSelect_UpdateState` and `CharacterSelect_SetRetrievingCharacters`). `LOGIN_STATE_CONNECTING` and `CHAR_LIST_RETRIEVING` are the exact enUS GlobalStrings keys.

## Implementation inventory

- `godot/rust/src/assets/player.rs`: shared player outfit catalogs, default Retail prewarm and asynchronous player preparation.
- `godot/rust/src/character_select.rs`: preparation lifetime and selected-model ownership.
- `godot/rust/src/character_select/background.rs` and `objects.rs`: campsite drawable readiness.
- `godot/session/src/lib.rs`: saved-token startup, rejection and account logout decisions.
- `godot/rust/src/startup.rs`, `account.rs`, `character_select_startup.rs`, and `lib.rs`: auth startup and glue/roster visibility projection.
- `godot/ui-model/src/ui/screens/{char_select_startup_component,login_component}.rs`: GlueDialog and shared login backdrop.

## Tests asserting this spec

- `assets::player::catalog_lifetime_tests`: real prepared equipment remains usable after its CSV source leaves.
- `godot/tests/charselect_scene_reveal.gd`: process-frame regression rejecting roster reveal before actual terrain and character meshes.
- `godot/session/tests/session.rs`: token startup, server rejection and account logout decisions; transport failure does not reveal Login.
- `godot/tests/saved_token_startup.gd`: private UDP fixture checks each startup frame for login visibility, shared backdrop and exact statuses, then verifies the roster, token rejection and Back to Login.
- `godot/tests/loading_backdrop_flow.gd`: launcher-token startup, full-size projected backdrop with uniform scaling, usable roster and destination world art at 1920×1080 and 2560×1080.
- Verified 2026-11-18 on private UDP 5886: 53 saved-token frames from first client draw through the rendered roster, zero with the login form. The rejection and Back cases also passed. Frame sequence, visibility ledger and both 3× status crops: `/syncthing/AgentShared/2026-11-18/token-skip-login/`.

## Known gaps (current cycle)

- [x] Published-base Windows process-frame regression and inspected 1920×1080 login/loading/camp/world captures accepted on 2026-10-14. Covered selection: Windows 1.706 s, Linux 2.398 s; differing release/debug builds do not establish cross-platform speed parity.
- [x] Current-master Linux process-frame reveal regression after preserving its SFID/SKID loader changes: PASS at `92e8f2d8e`, inspected 1920×1080 camp/model. Existing sky skin525143 bytes authenticate against current CASC and require an FDID alias in packaging; private proof supplied that alias without a loader fallback.

## Out of scope

- Publication and production access remain prohibited by the security hold.
