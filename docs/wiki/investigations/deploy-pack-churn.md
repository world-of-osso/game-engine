# Launcher pack deploy churn

R2 index comparisons show large pack-set movement across client deploys. A cold local cache loses chunk-to-pack locations, so changed content can move many unchanged chunks into different packs even though chunk hashes and pack bytes are content-addressed.

## Findings

VERIFIED, R2: Live `manifest-v3.json` points to index `436d05a0b7f09f0cab82523bbd6b3ed3fc366da70fa358620aa8ebb563342492` (170,238,009 compressed bytes; 677,887,152 uncompressed bytes). The lead confirmed it is live and `6b5e3708…` was the previous live index.

VERIFIED, INDEX COMPARISON (`6b5e3708…` → cold-built `436d05a0…`): The indexes have 7,099 and 7,123 referenced packs. The cold-built current index references 3,235 pack IDs absent from the previous index and no longer references 3,211 old pack IDs; those current-only pack sizes sum to 107,096,135,540 bytes. VERIFIED: This is index-set churn, not an upload-byte count, because R2 can already contain old, unreferenced pack objects.

VERIFIED, FILE IDENTITIES: Five existing file paths changed size or SHA256: `data/local-listfile-cache.sqlite`, `game-engine-windows-x86_64`, `godot/.godot/uid_cache.bin`, `lib/game_engine_godot.dll`, and `lib/libgame_engine_godot.so`. VERIFIED: The current index adds 5,580 paths. VERIFIED: Another 638,788 same-path files keep identical size and SHA256 but have at least one chunk at a different pack or offset.

VERIFIED, CHUNK DIGESTS: The current index contains 1,076,845,523 bytes of distinct chunk payload whose SHA256 is absent from the previous index. INFERRED, SEEDED-BUILD SIMULATION: Reusing prior `group:sha256` entries leaves 3,573 new group-scoped chunks (1,077,235,039 payload bytes); the existing 32 MiB pack rule places them in 40 candidate packs totaling 1,077,249,651 bytes (1.077 GB decimal). That is 2.07% of 52 GB or 1.87% of 57.7 GB. This is a chunk-payload proxy, not a raw changed-byte count; chunk boundaries can include unchanged bytes. Actual R2 transfer can be lower if any generated pack objects already exist. The exact uploaded-object subset is UNVERIFIED because R2 pack-object listings timed out; no R2 writes were made.

## Cause and fix

VERIFIED, CODE: `scripts/launcher_packs.py` starts with an empty chunk index when the local cache has been removed. VERIFIED, CODE: It sorts unseen `group:chunk-sha256` keys and fills sequential 32 MiB packs. INFERRED, CODE + INDEX: Adding new hashes can move pack boundaries, which explains why 638,788 unchanged files moved while only five existing file identities changed.

VERIFIED, CODE: A publish now validates and seeds from the compressed index named by the live v3 root. INFERRED: This preserves published chunk locations when the local cache is cold. VERIFIED, CODE: `pack-upload.txt` contains current pack IDs absent from the live index; both pack copy and verification use this list. VERIFIED, CODE: Rclone skips listed objects already present in the bucket, so the 40 packs / 1.077 GB is the candidate set, not a guaranteed transfer count. VERIFIED, TEST: Through `agent-run`, `test_launcher_packs.py` passes 10/10 and `test_mapped_deploy.py` passes 4/4. VERIFIED, CODE: The `OSSPACK\x01` payload format and launcher manifest protocol are unchanged.

## GC proposal (not run)

PROPOSED, RETENTION: Keep the live index plus the previous three indexes: `436d05a0…`, `6b5e3708…`, `72102b64…`, and `c54ed39f…`. INFERRED, INDEX TIMESTAMPS: The R2 index listing showed those as the four newest index objects; the lead confirmed 436d is live and 6b5 was its previous live index. VERIFIED, R2 LISTING: `07cf42a1…` is older than this proposed rollback window.

VERIFIED, R2 LISTING (2026-11-12): `packs/` contains 20,446 objects totaling 674,102,279,847 bytes (627.807 GiB). INFERRED: This `packs/` prefix alone exceeding the earlier whole-bucket count/size means those observations differ in time or scope.

VERIFIED, RETAINED INDEXES: The live index and previous three indexes reference 13,880 distinct pack IDs; all 13,880 exist in R2. VERIFIED, DRY RUN: `rclone delete` exited 0 and emitted 6,566 skipped-delete notices for candidate packs totaling 215,942,692,216 bytes (215.943 GB / 201.112 GiB). No remote objects were deleted.

The generated candidate list is `target/deploy/pack-churn-analysis/unreferenced-pack-ids.txt`. After confirming no deploy is active and no unpublished index is pending, the dry-run command is:

```text
rclone delete woo-r2:worldofosso-client/packs --files-from-raw /home/osso/.worktrees/game-engine-s2/target/deploy/pack-churn-analysis/unreferenced-pack-ids.txt --fast-list --dry-run --log-level INFO
```

The destructive command, not run, is the same command without `--dry-run` and `--log-level INFO`. Review the complete candidate list before any deletion.

## Sources

- [Mapped deploy](../../../scripts/mapped_deploy.py) — index seeding and filtered pack publication.
- [Pack builder](../../../scripts/launcher_packs.py) — chunk index and pack construction.
- [Deploy workflow](../../deploy.md) — publication order and remote safety.
- [Player-bundle contract](../../specs/player-bundle.md) — required behavior.

## See Also

- [[offline-asset-closure]] — shipped-data closure is separate from pack identity and publication.
