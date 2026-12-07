extends "res://tests/questlog_fidelity_live.gd"

## Real account/UDP5931 only. Source Feero4484/quest976/path35873.
## QF_ACCOUNT=fb_escort_modern|fb_escort_forever. QF_ESCORT_OUTCOME=death uses private admin damage.
## Ambient world population is excluded by private fixture, not actor stat edits.
const ESCORT_QUEST := 976
const ESCORT_NAME := "Feero Ironhand"
# SpellName/SpellEffect.csv70391: Wrath effect2; Regrowth heal10 + periodic heal8.
const WRATH := 5176
const REGROWTH := 8936
const FIRST_AMBUSHER := "Dark Strand Assassin"
const AMBUSH_NAMES := [FIRST_AMBUSHER, "Forsaken Scout", "Aligar the Tormentor", "Balizar the Umbrage", "Caedakar the Vicious"]
const ESCORT_DEADLINE_MS := 1200000
const FOLLOW_DISTANCE := 8.0
var seen_ambushes: Dictionary = {}
# TDB 448404 row1: Emotes15 ONESHOT_ROAR -> AnimationData74.
const ROAR := 74
var escort_id: int = 0
var escort_start: Vector3
var roar_frames: int = 0
var roar_returned: bool = false
var next_roar_capture: int = 0
var roar_positioned: bool = false
var roar_capture: String = ""
var wave_captures: Array[String] = []

func run_test() -> void:
	root.size = Vector2i(1920, 1080)
	if OS.get_environment("GODOT_TEST_SERVER") != "127.0.0.1:5931":
		fail("Escort fixture requires owned UDP5931")
		return
	var prove_death := OS.get_environment("QF_ESCORT_OUTCOME") == "death"
	if prove_death and OS.get_environment("QF_SKIN") != "forever":
		fail("Escort death proof requires the Forever skin")
		return
	shots = OS.get_environment("QF_SHOTS").trim_suffix("/") + "/"
	DirAccess.make_dir_recursive_absolute(shots)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	# Exercise the real --screen inworld startup path with owned credentials.
	# Character-select interaction is not this fixture's acceptance boundary.
	if not await wait_frames(func(): return client.account_state().screen == "InWorld" and client.account_state().local_player_position != null, "private startup in world", 180000):
		return
	if not await check_skin() or not await check_escort(prove_death):
		fail("Native escort did not reach the expected outcome")
		return
	if not prove_death:
		RenderingServer.frame_pre_draw.disconnect(observe_roar)
		RenderingServer.frame_post_draw.disconnect(capture_roar)
	client.free()
	quit(0)

func check_escort(prove_death: bool) -> bool:
	if not prove_death and not prepare_credit_run():
		return false
	if not await wait_frames(func(): return not player_dead(), "private account alive"):
		return false
	if not await accept_escort(prove_death):
		return false
	if prove_death:
		return await watch_escort_death()
	return await protect_escort()

func prepare_credit_run() -> bool:
	return admin(["revive", character_name()]) \
		and admin(["learn-spell", character_name(), str(WRATH)]) \
		and admin(["learn-spell", character_name(), str(REGROWTH)])

func accept_escort(prove_death: bool) -> bool:
	var giver := await locate(ESCORT_NAME)
	if giver.is_empty():
		return false
	if in_log(client.quest_state(), ESCORT_QUEST):
		if not await abandon_previous_escort():
			return false
	# Native right-click only interacts within 5 yards (merchant.rs INTERACT_RANGE).
	if not await approach(giver.id, 5.0):
		fail("Could not reach native interaction range for Feero")
		return false
	if prove_death:
		if not await send_live_cli(["quest", "interact", "--npc", ESCORT_NAME]):
			return false
		if not await wait_quest(func(s): return s.frame_open and s.get("page") == "Greeting" and s.npc == giver.id, "real escort greeting"):
			return false
	else:
		var visible := await find_unit(ESCORT_NAME)
		if not await open_giver(visible):
			return false
	var index: int = Array(client.quest_state().greeting_quests).find("Supplies to Auberdine")
	if index < 0:
		fail("Authentic quest976 not offered")
		return false
	await click_control(quest_control("QuestFrameUI", "QuestTitleButton%dText" % (index + 1)))
	if not await wait_quest(func(s): return s.get("page") == "Detail" and s.quest_id == ESCORT_QUEST, "escort976 detail"):
		return false
	await capture("01-accept.png")
	escort_id = giver.id
	escort_start = unit_by_id(escort_id).global_position
	await click_control(quest_control("QuestFrameUI", "QuestFrameAcceptButton"))
	return await wait_quest(func(s): return in_log(s, ESCORT_QUEST), "real escort acceptance")

func protect_escort() -> bool:
	RenderingServer.frame_pre_draw.connect(observe_roar)
	RenderingServer.frame_post_draw.connect(capture_roar)
	# Ten authentic combatants plus the48-node walk use ordinary low-rank casts.
	var deadline := Time.get_ticks_msec() + ESCORT_DEADLINE_MS
	var walked := false
	var heard_source_speech := false
	var step := 0
	while Time.get_ticks_msec() < deadline:
		await frames(2)
		var entry := log_entry(client.quest_state(), ESCORT_QUEST)
		if entry.get("failed", false) or player_dead():
			await capture("failed.png")
			fail("Private escort or player died before source credit")
			return false
		if not heard_source_speech:
			for label: Label in client.find_children("*", "Label", true, false):
				if label.is_visible_in_tree() and label.text.contains("We must move quickly."):
					heard_source_speech = true
					await capture("02-source-speech.png")
		if entry.get("completed", false):
			if not walked or not heard_source_speech or seen_ambushes.size() != AMBUSH_NAMES.size() or not roar_returned:
				fail("Credit without observed walking/source speech/all five ambusher identities and completed roar")
				return false
			await capture("05-complete.png")
			print("PASS ESCORT976 skin=", OS.get_environment("QF_SKIN"), " walked=true ambushes=", seen_ambushes.keys(), " server_completed=true")
			return true
		var escort := unit_by_id(escort_id) as Node3D
		if escort == null or not client.unit_alive(escort_id):
			# The authored final waypoint despawns Feero. Credit and despawn can arrive
			# together after a slow rendered frame; wait for the real quest terminal state.
			if not await wait_quest(escort_terminal, "escort credit or failure after actor removal", 5000):
				return false
			continue
		if not walked and escort.global_position.distance_to(escort_start) > 5.0:
			walked = true
			await capture("02-walking.png")
		var attacked := false
		for name in AMBUSH_NAMES:
			for unit in units_named(name):
				var area: Node = unit.find_child("UnitPick", true, false)
				if area == null or unit.global_position.distance_to(player_position()) > 35.0:
					continue
				var id: int = area.get_meta("unit_server_id")
				if client.unit_alive(id):
					if name == "Forsaken Scout" and not roar_positioned and not roar_returned:
						if not await separate_player_for_roar(escort):
							return false
						roar_positioned = true
					await cast_live_spell(WRATH, id)
					await create_timer(2.5).timeout
					await cast_live_spell(REGROWTH, escort_id)
					await create_timer(3.5).timeout
					attacked = true
					break
			if attacked:
				break
		if not attacked and not await follow_escort(escort):
			return false
		step += 1
		if step % 10 == 0:
			print("ESCORT_TRACE position=", escort.global_position, " quest=", entry, " waves=", seen_ambushes.keys())
		await create_timer(0.2).timeout
	await capture("timeout.png")
	fail("Escort976 did not complete in1200s; inspect authored path/ambush trace")
	return false

func follow_escort(escort: Node3D) -> bool:
	var to_escort: Vector3 = escort.global_position - player_position()
	if to_escort.length() <= FOLLOW_DISTANCE:
		return true
	var heading := rad_to_deg(atan2(to_escort.x, to_escort.z))
	return await send_live_cli(["movement", "forward", "--seconds", "1.0", "--yaw-degrees", str(heading)])

func watch_escort_death() -> bool:
	if not await wait_frames(escort_is_visible_and_alive, "live rendered Feero after acceptance"):
		return false
	var deadline := Time.get_ticks_msec() + ESCORT_DEADLINE_MS
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var escort := unit_by_id(escort_id) as Node3D
		if escort == null or not client.unit_alive(escort_id) or player_dead() or escort_terminal(client.quest_state()):
			fail("Expected a living Feero, living player and active quest at the first ambush")
			return false
		observe_wave_visibility()
		if seen_ambushes.has(FIRST_AMBUSHER):
			for file in wave_captures:
				await capture(file)
			return await drive_escort_death()
		if not await follow_escort(escort):
			return false
	fail("Did not observe the first ambush")
	return false

func drive_escort_death() -> bool:
	var damage := OS.get_environment("QF_ESCORT_DEATH_DAMAGE")
	if not damage.is_valid_int() or int(damage) <= 0:
		fail("Private death fixture requires a positive QF_ESCORT_DEATH_DAMAGE")
		return false
	if not admin(["damage", character_name(), damage, str(escort_id)]):
		return false
	if not await wait_frames(func(): return unit_by_id(escort_id) != null and not client.unit_alive(escort_id) and not player_dead(), "replicated Feero corpse after admin damage"):
		return false
	return await check_escort_failure()

func escort_is_visible_and_alive() -> bool:
	return client.unit_alive(escort_id) and client.unit_display(escort_id).get("visual", false)

func check_escort_failure() -> bool:
	await face_unit(escort_id)
	if not client.unit_display(escort_id).get("visual", false):
		fail("Feero's corpse is not rendered")
		return false
	await capture("04-feero-dead.png")
	if not await wait_quest(escort_terminal, "authoritative quest failure after Feero died"):
		return false
	var entry := log_entry(client.quest_state(), ESCORT_QUEST)
	if not entry.failed or entry.completed:
		fail("Expected failed, incomplete quest 976: %s" % entry)
		return false
	if not await wait_frames(failed_escort_tracker_visible, "rendered failed quest tracker"):
		return false
	await capture("05-failed-tracker.png")
	print("PASS ESCORT976_DEATH skin=forever actor=", escort_id, " assassin=", seen_ambushes[FIRST_AMBUSHER], " driver=admin_damage server_failed=true server_completed=false tracker_failed=true")
	return true

func failed_escort_tracker_visible() -> bool:
	var tracker: Dictionary = client.objective_tracker_state()
	if not tracker.get("visible", false) or tracker.get("collapsed", true) or tracker.get("quests_collapsed", true):
		return false
	for quest in tracker.get("quests", []):
		if quest.quest_id == ESCORT_QUEST:
			return quest.title == "Supplies to Auberdine - Failed" and quest.lines.has("Quest completion failed.")
	return false

func escort_terminal(state: Dictionary) -> bool:
	var entry := log_entry(state, ESCORT_QUEST)
	return entry.get("completed", false) or entry.get("failed", false)

# Observe distinct, actually loaded ambusher visuals independently of combat casts.
# All three final actors may die while the main loop waits on the first cast timer.
func observe_wave_visibility() -> void:
	for name in AMBUSH_NAMES:
		if seen_ambushes.has(name):
			continue
		for unit in units_named(name):
			var area: Node = unit.find_child("UnitPick", true, false)
			if area == null or unit.global_position.distance_to(player_position()) > 35.0:
				continue
			var id: int = area.get_meta("unit_server_id")
			var display: Dictionary = client.unit_display(id)
			if not display.get("visual", false):
				continue
			seen_ambushes[name] = id
			wave_captures.append("03-ambush-%s.png" % name.to_lower().replace(" ", "-"))
			print("ESCORT_WAVE_VISIBLE name=", name, " actor=", id, " display=", display.display_id)
			break

# The regular combat loop waits on timers. Observe each render independently so
# those waits cannot hide either the short emote or concurrent final-wave actors.
func observe_roar() -> void:
	if escort_id == 0:
		return
	observe_wave_visibility()
	if roar_returned:
		return
	var action: int = client.unit_action_id(escort_id)
	if action == ROAR:
		roar_frames += 1
		var now := Time.get_ticks_msec()
		if now >= next_roar_capture:
			roar_capture = "04-roar-%04d.png" % roar_frames
			next_roar_capture = now + 150
	elif roar_frames > 0:
		roar_returned = true
		roar_capture = "04-roar-returned.png"
		print("PASS ESCORT_ROAR actor=", escort_id, " action=74 rendered_frames=", roar_frames, " returned_action=", action)

# Separate the two live bodies with ordinary movement before the short emote,
# so the normal gameplay camera can see Feero's pose without player occlusion.
func separate_player_for_roar(escort: Node3D) -> bool:
	if player_position().distance_to(escort.global_position) < 3.0:
		var side := escort.global_basis.x.slide(Vector3.UP).normalized()
		var heading := rad_to_deg(atan2(side.x, side.z))
		if not await send_live_cli(["movement", "forward", "--seconds", "0.8", "--yaw-degrees", str(heading)]):
			return false
		await create_timer(1.0).timeout
	return true

func capture_roar() -> void:
	for file in wave_captures:
		save_capture(file)
	wave_captures.clear()
	if roar_capture.is_empty():
		return
	save_capture(roar_capture)
	roar_capture = ""

func abandon_previous_escort() -> bool:
	await tap(KEY_L)
	await click_control(quest_control("WorldMapUI", "QuestLogTitle976"))
	await click_control(quest_control("WorldMapUI", "QuestMapFrameAbandonButton"))
	if not await wait_frames(func(): return client.find_child("StaticPopup1Button1", true, false) != null, "previous attempt abandon confirmation"):
		return false
	await click_control(quest_control("StaticPopupUI", "StaticPopup1Button1"))
	if not await wait_quest(func(s): return not in_log(s, ESCORT_QUEST), "previous failed escort abandoned"):
		return false
	await tap(KEY_L)
	return true

func cast_live_spell(spell: int, target: int) -> void:
	await send_live_cli(["spell", "cast", "--spell", str(spell), "--target", str(target)])

func send_live_cli(arguments: Array) -> bool:
	var socket := "/tmp/game-engine-%d.sock" % OS.get_process_id()
	var argv := PackedStringArray(["--socket", socket] + arguments)
	var pid := OS.create_process(OS.get_environment("QF_CLI"), argv, false)
	if pid < 0:
		fail("Cannot launch owned native IPC command")
		return false
	var deadline := Time.get_ticks_msec() + 15000
	while OS.is_process_running(pid) and Time.get_ticks_msec() < deadline:
		await process_frame
	if OS.is_process_running(pid):
		OS.kill(pid)
		fail("Owned native IPC command timed out: " + str(arguments))
		return false
	var code := OS.get_process_exit_code(pid)
	if code != 0:
		fail("Owned native IPC command failed: %s exit%d" % [arguments, code])
		return false
	return true
