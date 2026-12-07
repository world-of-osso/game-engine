extends "res://tests/escort_quests_live.gd"

## Quest 12296 with shipped map 571 spawns. Admin calls move only the player.
const LIFE_OR_DEATH := 12296
const QUEST_GIVER := "Rheanna"
const LIFE_TITLE := "Life or Death"
const WOUNDED := "Wounded Westfall Infantry"
const CREDIT_REQUIRED := 10
const RESPAWN_MS := 300000
const RUN_LIMIT_MS := 850000
# content_creature GUIDs 20104185, 20104187, 20104184, 20104189,
# 20104188, 20104181, 20104190, 20104182, in this proof's visit order.
const SPAWNS := [
	Vector3(4096.38, 280.065, 2901.66),
	Vector3(4065.72, 280.652, 2897.43),
	Vector3(4061.91, 285.016, 2848.54),
	Vector3(4118.52, 285.096, 2838.18),
	Vector3(4086.66, 287.166, 2822.89),
	Vector3(4173.72, 283.362, 2932.61),
	Vector3(4184.69, 284.83, 2980.58),
	Vector3(3995.66, 272.487, 2843.98),
]

func run_test() -> void:
	root.size = Vector2i(1920, 1080)
	var server := OS.get_environment("GODOT_TEST_SERVER")
	if server != "127.0.0.1:5947" or OS.get_environment("QF_SKIN") != "forever":
		fail("Requires the private Forever server on UDP 5947")
		return
	shots = OS.get_environment("QF_SHOTS").trim_suffix("/") + "/"
	DirAccess.make_dir_recursive_absolute(shots)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	if not await wait_frames(func(): return client.account_state().screen == "InWorld" and client.account_state().local_player_position != null, "private startup in world", 180000):
		return
	if not await check_skin():
		return
	if not admin(["learn-spell", character_name(), str(REGROWTH)]):
		return
	if not await wait_frames(func(): return client.spells_state().catalog_ready, "Regrowth catalog", 120000):
		return
	if not await accept_life_or_death():
		return
	if not await heal_to_completion():
		return
	if not await wait_quest(func(s): return log_entry(s, LIFE_OR_DEATH).get("completed", false), "authoritative quest completion"):
		return
	await capture("05-completed.png")
	print("PASS LIFE_OR_DEATH Forever ", log_entry(client.quest_state(), LIFE_OR_DEATH))
	client.free()
	quit(0)

func accept_life_or_death() -> bool:
	var giver := await locate(QUEST_GIVER)
	if giver.is_empty() or not await approach(giver.id, 4.0):
		fail("Rheanna is not in interaction range")
		return false
	if not await send_live_cli(["quest", "interact", "--npc", QUEST_GIVER]):
		return false
	if not await wait_quest(func(s): return s.frame_open and s.get("page") == "Greeting" and s.npc == giver.id, "Rheanna greeting"):
		return false
	var index: int = Array(client.quest_state().greeting_quests).find(LIFE_TITLE)
	if index < 0 or in_log(client.quest_state(), LIFE_OR_DEATH):
		fail("Quest 12296 must be offered and not yet accepted")
		return false
	await click_control(quest_control("QuestFrameUI", "QuestTitleButton%dText" % (index + 1)))
	if not await wait_quest(func(s): return s.get("page") == "Detail" and s.quest_id == LIFE_OR_DEATH, "Life or Death details"):
		return false
	await capture("01-accept.png")
	await click_control(quest_control("QuestFrameUI", "QuestFrameAcceptButton"))
	return await wait_quest(func(s): return in_log(s, LIFE_OR_DEATH) and healing_count(s) == 0, "Life or Death accepted with zero credit")

func healing_count(state: Dictionary) -> int:
	var objectives: Array = Array(log_entry(state, LIFE_OR_DEATH).get("objectives", []))
	if objectives.size() != 1:
		return -1
	return int(String(objectives[0]).get_slice("/", 0))

func heal_to_completion() -> bool:
	var ready_at := {}
	var deadline := Time.get_ticks_msec() + RUN_LIMIT_MS
	var count := 0
	while Time.get_ticks_msec() < deadline:
		for spawn: Vector3 in SPAWNS:
			if Time.get_ticks_msec() < ready_at.get(spawn, 0):
				continue
			var result := await try_heal_infantry(spawn, count)
			if result < 0:
				return false
			if result == 0:
				continue
			count += 1
			ready_at[spawn] = Time.get_ticks_msec() + RESPAWN_MS
			if count == CREDIT_REQUIRED:
				return true
		await create_timer(3).timeout
	fail("Only %d/10 authored credits before the natural-respawn deadline" % count)
	return false

# Result: -1 test failed, 0 spawn not available, 1 one credited heal.
func try_heal_infantry(spawn: Vector3, before: int) -> int:
	var at := spawn + Vector3(5, 0, 5)
	if not admin(["teleport", character_name(), "571", str(at.x), str(-at.z), str(at.y)]):
		return -1
	if not await wait_frames(func(): return player_position().distance_to(at) < 4.0, "player arrival by the authored spawn", 60000):
		return -1
	var actor_id := await wait_infantry(spawn, 3500)
	if actor_id == 0:
		return 0
	var actor := unit_by_id(actor_id) as Node3D
	var start := actor.global_position
	if before == 0:
		if not await wait_frames(func(): return client.unit_display(actor_id).get("visual", false), "rendered wounded infantry"):
			return -1
		await face_for_evidence(actor)
		await capture("02-before-heal.png")
	if not client.unit_alive(actor_id):
		return 0
	if not await send_live_cli(["spell", "cast", "--spell", str(REGROWTH), "--target", str(actor_id)]):
		return -1
	if not await wait_quest(func(s): return healing_count(s) == before + 1, "authored credit %d/10" % (before + 1), 16000, false):
		if not client.unit_alive(actor_id):
			print("LIFE_OR_DEATH uncredited actor died: ", actor_id)
			return 0
		await capture("credit-timeout-%02d.png" % (before + 1))
		fail("Living infantry did not grant authored credit after cast: %d" % actor_id)
		return -1
	print("LIFE_OR_DEATH authored cast=", REGROWTH, " actor=", actor_id, " start=", start, " credit=", before + 1)
	if before == 0:
		if not await wait_frames(func(): return is_instance_valid(actor) and actor.global_position.distance_to(start) > 2.0, "authored waypoint movement", 12000):
			return -1
		await face_for_evidence(actor)
		await capture("03-walking-credit-01.png")
	if before == 7:
		await capture("04-credit-08.png")
	return 1

func wait_infantry(spawn: Vector3, timeout_ms: int) -> int:
	var deadline := Time.get_ticks_msec() + timeout_ms
	while Time.get_ticks_msec() < deadline:
		await process_frame
		for unit: Node3D in units_named(WOUNDED):
			if unit.global_position.distance_to(spawn) > 10.0:
				continue
			var picker: Node = unit.find_child("UnitPick", true, false)
			if picker != null:
				var id: int = picker.get_meta("unit_server_id")
				if client.unit_alive(id):
					return id
	return 0

func face_for_evidence(actor: Node3D) -> void:
	var to_actor := actor.global_position - player_position()
	var orbit := rad_to_deg(wrapf(atan2(to_actor.x, to_actor.z) - PI, -PI, PI))
	await send_live_cli(["camera", "set", "--yaw-degrees", str(orbit), "--pitch-degrees", "-12"])
	await frames(6)
