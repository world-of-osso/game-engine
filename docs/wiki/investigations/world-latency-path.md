# Forever game-link RTT and authoritative movement delay

Forever's `FPS … RTT … ms` row shows Lightyear's smoothed round-trip measurement for the game UDP link. That measurement is not the delay from input to verified movement or pixels. Fixing the displayed RTT does not make the 50 ms authoritative movement step run sooner.

## What goes into the readout

- **VERIFIED (source):** `godot/network/src/lib.rs` takes the nonzero `Link.stats.rtt` in the worker once per second. `godot/rust/src/account.rs` exposes it for the active account. `godot/rust/src/minimap.rs::refresh_minimap_info_bar` samples again once per second; `godot/ui-model/src/minimap_info_bar.rs` truncates it to integer milliseconds and renders unavailable values as `--`. FPS is from `Engine::get_frames_per_second`. Godot frame time delays the display refresh, not the worker's RTT samples.
- **VERIFIED (Lightyear 0.28.0 source):** `lightyear_transport/src/packet/header.rs::record_newly_acked_packet` subtracts the packet's logical send time from the logical receive time of a packet whose header acknowledges it. Clocks are `Time<Real>::elapsed` taken in the app schedules, not timestamps at the NIC. ACKs are carried on outgoing transport packet headers (last packet ID and a 32-bit history). They can wait for outgoing traffic and can account for multiple received packets in one header.
- **VERIFIED (Lightyear 0.28.0 source):** `lightyear_sync/src/ping/plugin.rs` consumes Ping/Pong in `PreUpdate` and queues them in `PostUpdate`. `ping/manager.rs` schedules default pings every 100 ms and samples elapsed local time from ping preparation to pong processing. It subtracts the remote duration from ping processing to pong preparation, encoded as a fractional tick duration. It does **not** subtract time waiting in a socket before `PreUpdate`, the other side's outbound queue after preparation, or the client's receive poll. It does not add a fixed 50 ms to any sample.
- **VERIFIED (Lightyear 0.28.0 source):** ACK and pong samples both enter the same EWMA in `lightyear_sync/src/ping/estimator.rs` (RTT smoothing factor 1/12 and outlier clamp after the first two samples). Busy app work can therefore affect the readout without any network change and differently from one packet to another.

## Scheduling and data paths

| Stage | Before | Implemented change / retained boundary |
| --- | --- | --- |
| Godot input | `GameClient::send_player_input` reports motion once per worked game frame. Unreliable `shared::protocol::InputChannel` has no timed send interval. Idle reports stop once, then go quiet. | No change to movement, rendering, or channel semantics. |
| Host enqueue → worker | `NetworkBridge::enqueue` waited for a 60 Hz (`16.667 ms`) worker update. | Host commands and real UDP input wake the existing worker. The 60 Hz maintenance deadline and 20 Hz fixed timeline remain. |
| Client Lightyear send | The worker serialized, built, and framed packets in `PostUpdate` but `UdpPlugin::send` drained only in the **next** `PreUpdate`. | Client UDP flushes in the same `PostUpdate`, after Netcode framing. |
| Server socket receive and transport replies | The app polled only at outer frames, nominally spaced 50 ms apart. Ping and Pong were already outside `FixedUpdate`, but shared the app's sleep and busy work. | Socket readiness can wake the idle app between fixed steps. The 5 ms app-start spacing bounds burst-driven work; it does not preempt an app frame. |
| Server movement | Player input was read and applied in `FixedUpdate`. | Keep 20 Hz and apply the same reports in order. New staging holds input across transport-only frames (Lightyear clears its message receivers in `Last`). |
| Server replication / send | `ReplicationMetadata` is 50 ms. Lightyear's Replicon bridge sends in `PostUpdate` following a due fixed checkpoint, not on an independent extra 50 ms hold. Channel data is batched or fragmented while building transport packets; the UDP sender can defer on kernel backpressure or its byte limit. | No simulation, replication timer, byte-limit setting, or wire change. More app updates can drain queued UDP sooner. |
| Client receive → Godot | Client worker decodes/forwards replication; Godot applies and projects on its next frame. | Remove the worker's idle poll wait, not the Godot frame wait or render pipeline. |

## Private loopback results — November 19, 2026

**VERIFIED:** One real game-server on UDP `127.0.0.1:5992` and a native Godot Forever client in Northshire, using private `headless-client.sh`, Vulkan and the disposable Latencypath character. The three windows used the same connection and scripted walking. Diagnostic switches restored the old clocks and client flush stage in both baseline windows; the position instrumentation and input staging ran in all windows. The captured footer actually says `RTT`, not `World` or `Home`; `baseline-forever.webp` and `ready-forever.webp` show the row. Images are identification receipts, not the numerical A/B. Loopback ICMP min/mean/max: **0.025/0.038/0.065 ms** (10 packets).

All values are **p50 / p95 in ms**, except rows with units as stated. Windows lasted 19.3 / 18.3 / 18.2 s. The software-renderer run below gives an additional server-only control. Baseline repeat is important: Godot FPS and server load changed over time. Do not subtract these percentiles or interpret all differences as causal.

| Timing boundary and evidence | First baseline | Readiness + same-update send | Warmed baseline repeat |
| --- | ---: | ---: | ---: |
| Godot generated movement reports, interval while scripted walks ran (includes pauses) | 44.06 / 347.29 | 17.00 / 31.34 | 10.98 / 21.97 |
| Godot enqueue → worker picks up exact input | 8.92 / 16.76 | **0.16 / 2.11** | 8.16 / 15.90 |
| Worker takes exact input → server stages the decoded input (combined egress, ingress, decoding) | 187.54 / 405.94 (128) | 56.30 / 190.86 (673) | 41.73 / 62.67 (1019) |
| Server arrival → UDP receive (`SO_TIMESTAMPNS` → receive syscall) | 173.57 / 394.96 (632) | 54.78 / 192.40 (1206) | 25.96 / 46.22 (884) |
| Server stages the decoded input → fixed input consumer | 19.27 / 28.27 | 12.96 / 20.62 | 8.18 / 12.64 |
| Fixed step start → authoritative position written, same-frame replication subset | 16.62 / 20.96 (5) | 10.71 / 14.42 (47) | 8.24 / 12.53 (250) |
| Position write → first Replicon mutation enqueue before next fixed step | 68.81 / 76.28 | 38.95 / 55.91 | 24.91 / 38.80 |
| Replicon enqueue → first UDP send of that app frame | 0.26 / 0.49 | 0.19 / 0.30 | 0.14 / 0.31 |
| Replicon mutation interval (one observed checkpoint batch, not another delay to add) | 341.77 / 468.69 | 84.11 / 219.46 | 50.53 / 61.83 |
| Server UDP send → client reads that datagram, loopback | 8.86 / 15.82 (73) | **0.21 / 1.61** (208) | 9.40 / 15.95 (395) |
| Worker forwards batch → Godot starts to apply same batch | 31.58 / 1634.70 | 6.35 / 19.24 | 6.16 / 14.05 |
| Godot starts → finishes applying same batch | 0.94 / 3.15 | 0.71 / 1.96 | 0.47 / 1.25 |
| Godot input → authoritative position projected, all stage joins on exact horizontal bits | 437.91 / 2290.56 (19) | 118.85 / 248.36 (114) | 80.33 / 106.80 (243) |
| Client Lightyear raw ping→pong | 548.22 / 885.17 | 174.06 / 432.29 | 82.69 / 115.58 |
| Residence subtracted by that pong | 341.02 / 463.48 | 118.95 / 269.14 | 31.25 / 56.84 |
| Client adjusted pong RTT sample | 206.33 / 451.84 | 50.61 / 200.58 | 52.34 / 77.41 |
| Client ordinary ACK RTT sample | 317.73 / 383.27 | 101.32 / 237.21 | 83.35 / 116.63 |
| **Forever HUD smoothed RTT sample before integer truncation** | **207.62 / 263.93** (16) | **89.84 / 211.71** (18) | **79.03 / 99.67** (18) |

**VERIFIED:** Inside each app frame Lightyear builds packets from ready channels; no nonzero additional channel timer was found on `InputChannel` or `PingChannel`. The measured client transport trace had median 0–1 whole messages/packet and p95 12 / 4 / 1; the server had median 0–1 and p95 11 / 5 / 10. Zero can mean a fragment with no whole messages; it is not evidence of an empty UDP packet. Inter-datagram send times (client p50 18.67 / 14.27 / 16.70 ms; server 311.50 / 71.62 / 49.75 ms) include traffic availability, batching, and overloaded/catch-up frames. The 512 KiB per-peer budget applies per UDP flush, not per second. It did not change, but more outer updates can increase the effective drain rate during a burst; this run did not measure sustained world-entry load. The 50 ms replication interval is a target, not an extra 50 ms delay once a due checkpoint has been enqueued. The send after Replicon enqueue measures the first datagram in the app frame, not a verified mutation-to-datagram join. The typed input probes and packet probes do not share an ID, so the table cannot split one input's worker egress from its ingress and decoding.

**VERIFIED:** Example trace, readiness window: exact datagram `5433794da3aa0900` arrived at the server kernel at `1795129812315071555` ns and was read at `1795129812396021041` ns (80.95 ms socket wait). Exact server→client datagram `6e7b655e95538e33` went from send `1795129815409776708` ns to client read `1795129815409877219` ns (0.101 ms including loopback). A separate reported position, joined by identical x/y/z bits: Godot enqueue `1795129814017940970`, worker `1795129814020277223`, server decoded `1795129814035291221`, fixed consumer `1795129814044373514`, authoritative position `1795129814044463815`, and Godot projection `1795129814177012027` ns (159.07 ms). Godot predicts ordinary local movement before this confirmation; projection is not proof of the first displayed pixel or of a visible correction.

**VERIFIED:** The full 10 s server frame reports in these windows show outer work mean 340.2 / 82.1 / 39.8 ms, with 30/30, 86/122, and 24/194 frames over the 50 ms budget. Godot median sampled FPS was 20.5 / 56.0 / 87.5. The server ran at 14.6 / 20.0 / 19.9 fixed steps per second in those reports. The 20 Hz configuration and 50 ms checkpoints were unchanged; loaded wall-time cadence was not. In a separate very slow (1 FPS Godot) software-renderer run, toggling **only** server wake changed server kernel ingress p50/p95 from 37.7/138.9 to 23.4/150.0 ms, HUD p50 from 89.1 to 61.1 ms, and server process CPU from 0.869 to 0.852 cores. That run did not complete the both-ready cell and is not a matched render/gameplay CPU comparison.

**VERIFIED:** The client no longer waits for its periodic worker poll to send new commands or read existing UDP traffic. The server candidate removes idle polling delay but does not uniformly improve busy-server tails; an active server app update cannot be preempted, and ACKs can still wait for outbound traffic. The mixed-load hardware run did not establish a net busy-server win or the production goal. **INFERRED:** With the desktop's reported 36–40 ms ICMP RTT to the unchanged host, a `<60 ms` displayed game-link goal leaves about 20–24 ms for all extra work. Do not increase the authoritative tick rate on this evidence. Check the server's reduced fixed-work branch with repeated matched loaded runs. If busy work still exceeds the budget, measure transport scheduling independent of the active simulation instead of changing the RTT display.

Raw UTC timestamps, `ab-windows.json`, `ab-receipt.json`, `replication-and-batches.json`, software-only controls, captures, and diagnostic patches: `/home/osso/.worktrees/logs/latency-path-2026-11-19/`. The trace joins encrypted datagrams by both endpoint ports, size, and a payload hash; it joins typed input/position stages by unique float bits, and worker/host batches by payload ID across all replication traffic. One batch ID does not identify a specific local position. For matching receive probes on one side, a valid kernel timestamp takes precedence over the Rust `arrival=0` record. Receiver queue latency uses kernel arrival → read without requiring a matching sender stamp. The client Rust socket hook records the read, not kernel arrival; only the server has a measured kernel-to-read split. The canonical world database was read-only; the proof did not touch production.

## Production transport-only sample — November 20, 2026

**VERIFIED:** On `agent-server` → production `sakuin`, one protocol-matched UDP link without account login gave HUD-equivalent RTT of 46 ms median, 50 ms p95 and 68 ms max (30 one-second samples, integer ms). Only the first sample was at or above 60 ms. Concurrent ICMP median was 37.30 ms, adjusted pong median 37.26 ms, and ordinary ACK median 50.02 ms. The 30 minutes before the probe held 20.0 ticks/s with 10.38 ms mean app work. The first probe window had two overdue updates and a 269.6 ms max; the first two adjusted pongs were 170.45 and 70.49 ms.

**INFERRED:** ACK timing explains most of the steady excess over ICMP in this sample; profile connection startup to locate the one threshold miss before changing the HUD, tick rate or host. An approved in-world production HUD sample under representative load is still missing. Evidence: `/home/osso/.worktrees/logs/prod-latency-2026-11-20/report.md`.

## Sources

- `godot/network/src/lib.rs`, `godot/rust/src/{account,gameplay,lib,minimap}.rs`, `godot/ui-model/src/minimap_info_bar.rs` — host integration and exact UI source.
- game-server `crates/server/src/{lib,network_runner}.rs`, `crates/server-combat/src/networking{,_inputs}.rs`, `vendor/lightyear_replication/src/{send,server}.rs` — fixed, receive, and replication order.
- shared-protocol `src/protocol/registration.rs`, `vendor/lightyear_udp/UPSTREAM.md`, `vendor/lightyear_udp/src/{lib,server,readiness}.rs` — channel settings, UDP scheduling and wait ownership.
- Pinned Cargo sources `lightyear_{messages,transport,sync,netcode}-0.28.0` — receive clearing, packing, headers and RTT math.

## See Also

- [[minimap]] — HUD footer and presentation.
- [[networking]] — the Godot worker.
- [[godot-replication]] — Replicon payload and Godot frame application.
