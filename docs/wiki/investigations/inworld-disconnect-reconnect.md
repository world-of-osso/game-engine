# In-world disconnect and reconnect

This investigation records why the Windows client stopped responding after server loss, and the fix that keeps local cast errors from stopping the account, shows a disconnect notice during token reconnect, and verifies recovery over UDP.

## Observed failure

VERIFIED, WINDOWS PROD: On 2026-11-13, the read-only Windows `godot.log` shows nine `Bags: LOS: the unit has no display` errors at lines 874–890, then `Follower Dungeons: No active account connection` at line 892 and repeated `Targeting: No active account connection` errors from line 894 onward. The PROD server log records the netcode client despawn and account logout at 19:50:57Z.

INFERRED, ROOT CAUSE: The Bags line-of-sight error was local validation, but the cast path wrapped its `String` as `SessionError`; `handle_frame_error` stops the account for that error type. The later account-connection errors follow that stop and are consistent with in-world frame steps trying to use the removed bridge.

VERIFIED, RETAIL REFERENCE: Local Retail `GlueParent.lua` defines generic disconnect error code 319 and routes `C_Login.GetLastError()` through `StaticPopup_Show` (`GlueParent.lua:21, 228–232, 330–336`). VERIFIED, SOURCE SCOPE: The exact English literal was not found in the inspected `GlueParent.lua` or `GlueDialogDefs.lua`; this does not establish whether Retail localizes it elsewhere. VERIFIED, ENGINE: The client shows the requested text, `You have been disconnected from the server.`, in its `DISCONNECTED` popup.

## Fix

VERIFIED, CODE: Cast methods now return `FrameError`, so local line-of-sight text becomes a client error and does not stop the account. `follow_selection_with_auto_attack` clears its victim when gameplay input is unavailable, and follower-dungeon actions do not dispatch during reconnect.

VERIFIED, CODE: World reconnect sets the disconnect feedback; the in-world host shows it through the existing `StaticPopupUI` stack and hides it when reconnect completes. A login-screen disconnect continues to use login feedback.

## UDP and visual proof

VERIFIED, PROCESS TEST: The owned loopback UDP server stops updates for 15 seconds. The client shows the Forever dialog, clears the old world, reauthenticates over a fresh UDP link, reloads terrain, restores gameplay input, and removes the dialog. The fixture exits 0 and logs no `Account session failed in ...` lines.

VERIFIED, TIMING: The client first observed the dialog at 10,651 ms after server silence; the configured Netcode timeout is 10,000 ms. The lead approved an 11,500 ms test bound to allow worker polling and a loaded client frame. This is not proof that the rendered dialog appears within a strict 10-second wall-clock bound.

VERIFIED, CAPTURE: The 1920×1080 screenshot and its 3× crop are `/syncthing/AgentShared/2026-11-13/disconnect/disconnect-dialog.png` and `disconnect-dialog-3x.png`; the crop is 1032×390 from a 344×130 popup region. The full process log is `udp-reconnect-visual.log` in the same directory.

VERIFIED, TESTS: `game-engine-session` passes 42 tests; `frame_error::tests::only_account_failures_stop_the_session` passes 1/1; `native_reconnect_fixture` builds and passes. The visual fixture also passes its refreshed-water pixel check.

VERIFIED, FIXTURE LIMIT: The synthetic server does not provide character-bone visuals, so the client logs a missing-character-visual diagnostic. It does not produce an account-session failure and does not affect the reconnect assertions.

## Dialog art and capture timing — 2026-11-13

VERIFIED, CAUSE OF THE BARE CAPTURE: the popup's first projection puts `StaticPopup1Border` and `StaticPopup1Background` in the loading wait, and the host redraws them one frame later. Temporary instrumentation (reverted, not committed) on the live reconnect run showed `DIAG_WAITING` for both frames at process frame 2032 and `DIAG_REDRAW waiting=2` at 2033. The fixture captured in the frame of the first projection, so the image had text and Okay but no border or backdrop.

VERIFIED, PROCESSING IS ENABLED: the suspected gap (only spellbook processes a `RegistryUi`) is not present in the pinned Godot build. All 16 `RegistryUi` hosts the live client held reported `is_processing() == true`, including hidden LoginUI, CharacterSelectUI and LoadingUI, and no code in the repo enables processing on them. `godot/tests/ui_arrival_redraw.gd` passes: a standalone host whose art arrives after its first projection draws it 2 ms later. With `set_process(false)` the same test fails after 15 s with `host processing=false`. Spellbook's `set_process(false)` on hide is the only processing change; its arrivals are drawn when it is shown again.

INFERRED, FIRST-FRAME WINDOW: a popup frame is bare for the one frame between its first projection and its redraw. The first run captured in that window; the later runs captured after it, and their frames are consistent with the redraw order above.

VERIFIED, CAPTURE: `world_reconnect_flow.gd` now waits up to 120 frames for both frames' texture parts to hold art and fails otherwise. The after capture shows the full dialog: `/syncthing/AgentShared/2026-11-13/disconnect/haiku-after-frame-3x.png` (1032×390 from the 344×130 popup region plus a 12 px margin).

OPEN, PRODUCT DECISION: a bare first frame is still possible by design. Options are to hide a frame's node while its art loads (this changes the first frame of every host) or to preload popup art before projecting it. Neither is implemented.

OPEN, FIXTURE ENVIRONMENT: `native_reconnect_fixture` exits 101 at phase 4 when the ADT water PNG cannot be saved to `data/diagnostics/godot-conversion/`, which is absent in the slot. The disconnect and reconnect checks before it pass.

## Sources

- [Session lifecycle](../../godot/session/src/lib.rs) — disconnect feedback and reconnect completion.
- [Frame error policy](../../godot/rust/src/frame_error.rs) and [client frame loop](../../godot/rust/src/lib.rs) — client versus account-session failures and in-world feedback projection.
- [Casting](../../godot/rust/src/spells/casting.rs) and [line of sight](../../godot/rust/src/line_of_sight.rs) — local cast validation.
- [Auto attack](../../godot/rust/src/auto_attack.rs), [follower dungeons](../../godot/rust/src/follower_dungeons.rs), and [party frames](../../godot/rust/src/party_frames.rs) — gameplay action gating and the static popup host.
- [Native reconnect fixture](../../godot/network/examples/native_reconnect_fixture.rs) and [Godot reconnect flow](../../godot/tests/world_reconnect_flow.gd) — owned UDP, timing, recovery and captures.
- [Networking system](../systems/networking.md) and [Godot conversion status](../systems/godot-conversion.md) — related architecture and lifecycle work.
- Local Retail source: `/syncthing/World of Warcraft/_retail_/BlizzardInterfaceCode/Interface/AddOns/Blizzard_GlueParent/Mainline/GlueParent.lua`.
- Windows log: `%APPDATA%/Godot/app_userdata/World of Osso/logs/godot.log`, read-only through `/home/osso/.worktrees/logs/lead/desktop_ps.py`.
- Test receipts: `disconnect-build.log`, `session-tests.log`, `frame-error-test.log`, and `udp-reconnect-visual.log` under `/syncthing/AgentShared/2026-11-13/disconnect/`.

## See Also

- [[networking]] — client transport and reconnect lifecycle.
- [[godot-conversion]] — native session and screen conversion status.
- [[ui-system]] — shared static-popup presentation.
