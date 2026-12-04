# UI Automation Debugging

Use the UI automation runner when you need proof that a UI flow actually works through the normal in-engine path.

## Entry Points

- JavaScript file: `--run-js-ui-script <path>` ([native UI automation spec](specs/native-ui-automation.md))
- The Bevy client's structured action file (`--run-ui-script`) has no Godot equivalent.

Example:

```bash
LOGIN_USER=alice LOGIN_PASS=secret cargo run -- --server 127.0.0.1:5000 --state login --run-js-ui-script debug/login.js
```

## JavaScript API

Available globals:

- `ui.click(name)`
- `ui.rightClick(name)` (InWorld only: right mouse button at the frame centre)
- `ui.type(text)`
- `ui.key(name)`
- `ui.mouseDown(button)`, `ui.mouseUp(button)` (InWorld only: press or release `"left"` or `"right"` at the window centre and keep it held in between, e.g. the survival fishing reel)
- `ui.waitForState(name, timeoutSecs)`
- `ui.waitForFrame(name, timeoutSecs)`
- `ui.dumpTree()`
- `ui.dumpUiTree()`
- `env.NAME`

Example:

```javascript
ui.waitForFrame("UsernameInput", 5.0);
ui.click("UsernameInput");
ui.type(env.LOGIN_USER);
ui.click("PasswordInput");
ui.type(env.LOGIN_PASS);
ui.click("ConnectButton");
ui.waitForState("CharSelect", 10.0);
ui.dumpTree();
```

## What Uses The Real UI Path

The automation runner is only valid for debugging because it does not write login resources directly for text entry.

It uses the same internal login helpers for:

- focusing edit boxes by clicking them
- typing characters into edit boxes
- handling login button clicks
- triggering the connect flow

Current scope:

- login and character-creation interactions use their scene's named-frame focus/action handlers
- waits and dump actions are generic runner actions
- script filenames are flag values, not model asset paths

## Debug Checklist

- Successful login script:
  `LOGIN_USER=alice LOGIN_PASS=secret cargo run -- --server 127.0.0.1:5000 --state login --run-js-ui-script debug/login.js`
- Failed login script:
  Run the same command with an invalid password and confirm the state does not reach `CharSelect`
- Reconnect script:
  Add a script that clicks `ReconnectButton` after a saved `user://auth_token` exists
- Login UI tree dump:
  Use a script that stops after `ui.dumpUiTree()`
- Post-login node tree dump:
  Use a script that waits for `CharSelect` and then calls `ui.dumpTree()`

## Character-creation draft

`cargo run -- --screen charcreate --run-js-ui-script debug/character-create.js`

The script selects Human/Warrior, switches both body types, selects pointed ears and an eye color through category dropdowns, types `DraftProof`, exercises camera controls, then navigates Back/Next. It leaves the draft open without submitting a character. Inspect it with the instance-specific IPC `dump-ui-tree` and `screenshot` commands; the name should remain `DraftProof` and the Ears value should be `Point`.

## Known Limitations

- Named-frame automation does not simulate physical pointer movement
- No general pointer movement model is exposed yet
- The JavaScript layer queues actions; Rust executes them
- Unsupported key names fail during script loading
