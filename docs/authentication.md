# Authentication

The game server requires username/password authentication. Passwords are hashed with argon2 before storage.

## Register a new account

On the native login screen, click **Create Account** to switch the existing username/password form to **Register** for the selected server. **Back to Login** retains entered credentials. Empty or whitespace-only fields show validation feedback without sending a request. See the [registration contract](specs/registration.md).

A pending-approval reply stays on the form with administrator-approval guidance and does not save a token. After approval, return to Login and submit the same credentials. A nonpending success saves the returned token and opens character select; a refusal shows the server error and permits retry.

## Login

Enter your username and password, then click Login. On success, the client saves a cached token using the [server-specific path](#storage). Subsequent token logins do not require the password.

A normal start with a saved token goes directly to [Forever character select](specs/character-select-loading.md), without showing the login form. It shows **Connecting**, then **Retrieving character list** until the roster is ready. Back or Change Account signs out of the account, removes the saved token, and opens the login form. In-world [Log Out](specs/logout.md) does not sign out of the account.

If a saved token is unknown or expired, the server rejects it. The client clears it, returns to the login form, and shows `Saved session expired. Please log in again.` Delete the relevant server's token file to force password re-entry.

### Launcher handoff

When the signed-in launcher starts the client, it passes the saved account token and its fingerprint-bound username in the child process's `GAME_ENGINE_ACCOUNT_TOKEN` and `GAME_ENGINE_ACCOUNT_NAME` environment. The client uses its normal token-login request and records the username↔token mapping used for per-account HUD layouts; it receives no password or token in command-line arguments. With no explicit `--server`, this startup connects to the Live realm and opens character select. A server rejection returns to the existing login form with server feedback and the username prefilled; the client does not retry with another credential source. A launcher 0.5.3 token has no saved username, so the newer launcher asks for account credentials before it starts the client and saves the username beside the token. Without a supplied username, the client uses only an existing authenticated local token mapping; if none exists, it keeps the login form open with an account-link message and does not send the unknown token. Direct client starts use a saved token for the selected realm when present. Only explicit gameplay shortcuts may submit configured credentials automatically. `--screen login` explicitly opens the form.

## How it works

1. **Register**: Client sends `RegisterRequest { username, password }` on AuthChannel to the selected server. `RegisterResponse { success, token, pending_approval, error }` distinguishes pending approval, immediate authentication and refusal. Pending approval takes precedence over `success` and never persists the response token.
2. **Login (password)**: Client sends `LoginRequest { token: None, username, password }`. Server looks up the account by username, verifies the password against the stored argon2 hash, and returns a session token.
3. **Login (token)**: Client sends `LoginRequest { token: Some(cached), username, password: "" }`. Server validates the token directly — no password check.

## Storage

Server-side (redb tables):
- `ACCOUNTS`: token (string) -> account_id (u64)
- `USERNAME_ACCOUNTS`: username (string) -> account_id (u64)
- `PASSWORDS`: account_id (u64) -> argon2 hash (bytes)
- `ACCOUNT_CHARACTERS`: account_id (u64) -> character_id list

Client-side engine tokens are plaintext files in Godot's writable `user://` directory, outside the shipped data tree:
- `worldofosso.com` and its subdomains share `auth_token`.
- Other server strings use `auth_token.<server>`, replacing `:` with `_` and `/` with `_`; for example, `auth_token.127.0.0.1_5000`.
- On Linux, `XDG_DATA_HOME` isolates engine tokens through Godot's user-data directory. `XDG_CONFIG_HOME` stores other per-user settings; it does not relocate the engine tokens. The headless `game-cli` uses a separate config-directory token cache.
- The client never reads or migrates tokens from an old shipped `data/` directory. Direct starts without a user token require login.

Initial login/registration is queued when the network worker is created, rather than waiting for main-thread connection handling. Lightyear buffers it until connected. Responses, token persistence, UI transitions, and world mutation remain main-thread work; sender readiness is prepared before dispatching responses so immediate character selection is not dropped.

## Security notes

- Passwords are transmitted in plaintext over UDP (lightyear netcode has no encryption). Acceptable for LAN/dev use only.
- Argon2 with random salt is used for password hashing server-side.
- Tokens are UUID v4 strings generated per-account.
