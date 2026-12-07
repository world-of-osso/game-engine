extends "res://tests/escort_quests_live.gd"

const KEESHAN_QUEST := 219
const GIVER_NAME := "Corporal Keeshan"
const KEESHAN_TITLE := "Missing In Action"
const SIT_GROUND := 97
const WALK := 4
const RUN := 5
const THREATS := ["Blackrock Tracker", "Blackrock Summoner", "Overlord Barbarius", "Blackrock Renegade", "Blackrock Scout", "Redridge Basher", "Redridge Mystic", "Redridge Alpha"]
const WRATH := 5176
const REGROWTH := 8936
var heal_next := true

func run_test() -> void:
	root.size = Vector2i(1920, 1080)
	if OS.get_environment("GODOT_TEST_SERVER") != "127.0.0.1:5949" or OS.get_environment("QF_SKIN") != "forever":
		fail("Keeshan fixture requires Forever and private UDP5949")
		return
	shots = OS.get_environment("QF_SHOTS").trim_suffix("/") + "/"
	DirAccess.make_dir_recursive_absolute(shots)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	if not await wait_frames(func(): return client.account_state().screen == "InWorld" and client.account_state().local_player_position != null, "private startup in world", 180000):
		return
	if not await wait_frames(func(): return client.spells_state().known.has(WRATH) and client.spells_state().known.has(REGROWTH), "private druid knows Wrath and Regrowth", 120000):
		return
	if await check_skin() and await accept_keeshan() and await follow_keeshan():
		client.free()
		quit(0)

func accept_keeshan() -> bool:
	var giver := await locate(GIVER_NAME)
	if giver.is_empty() or not await approach(giver.id, 4.0):
		fail("Keeshan is not in interaction range")
		return false
	var visual: Dictionary = client.unit_display(giver.id)
	if not visual.get("visual", false):
		fail("Keeshan has no rendered model: " + str(visual))
		return false
	if not await send_live_cli(["quest", "interact", "--npc", GIVER_NAME]):
		return false
	if not await wait_quest(func(s): return s.frame_open and s.get("page") == "Greeting" and s.npc == giver.id, "Keeshan greeting"):
		return false
	var index: int = Array(client.quest_state().greeting_quests).find(KEESHAN_TITLE)
	if index < 0 or in_log(client.quest_state(), KEESHAN_QUEST):
		fail("Quest 219 must be offered and not yet accepted")
		return false
	await click_control(quest_control("QuestFrameUI", "QuestTitleButton%dText" % (index + 1)))
	if not await wait_quest(func(s): return s.get("page") == "Detail" and s.quest_id == KEESHAN_QUEST, "quest 219 detail"):
		return false
	await capture("01-accept.png")
	escort_id = giver.id
	escort_start = unit_by_id(escort_id).global_position
	await click_control(quest_control("QuestFrameUI", "QuestFrameAcceptButton"))
	return await wait_quest(func(s): return in_log(s, KEESHAN_QUEST), "quest 219 accepted")

func follow_keeshan() -> bool:
	var walked := false
	var sat := false
	var rose := false
	var ran := false
	var rest_point := Vector3.INF
	var deadline := Time.get_ticks_msec() + 900000
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var state := log_entry(client.quest_state(), KEESHAN_QUEST)
		if state.get("failed", false) or player_dead():
			await capture("failed.png")
			fail("Escort quest failed or the player died before credit")
			return false
		if state.get("completed", false):
			if not walked or not sat or not rose or not ran:
				fail("Credit did not prove the authored move/rest/resume/run sequence")
				return false
			await capture("06-complete.png")
			print("PASS ESCORT219 Forever walked=true seated=true resumed=true ran=true server_completed=true actor=", escort_id)
			return true
		var actor := unit_by_id(escort_id) as Node3D
		if actor == null:
			if not await wait_quest(func(s): return log_entry(s, KEESHAN_QUEST).get("completed", false), "credit after actor removal", 3000):
				return false
			continue
		var visual: Dictionary = client.unit_display(escort_id)
		var animation: int = visual.get("animation", -1)
		if visual.get("visual", false):
			if not walked and animation == WALK and actor.global_position.distance_to(escort_start) > 5.0:
				walked = true
				await capture("02-walking.png")
			if not sat and animation == SIT_GROUND:
				sat = true
				rest_point = actor.global_position
				if not await face_for_capture(actor, "03-sitting.png"):
					return false
				print("ESCORT219 seated at ", rest_point, " display=", visual.display_id)
			if sat and not rose and animation != SIT_GROUND:
				rose = true
				await capture("04-stood.png")
			if rose and not ran and animation == RUN and actor.global_position.distance_to(rest_point) > 8.0:
				ran = true
				await capture("05-running.png")
		await protect_keeshan(actor)
		if not await follow_escort(actor):
			return false
		await create_timer(0.20).timeout
	await capture("timeout.png")
	fail("No authoritative completion of quest 219 within 900s")
	return false

func protect_keeshan(actor: Node3D) -> void:
	var threat := nearby_threat(actor.global_position)
	if threat == 0:
		return
	if heal_next:
		await cast_live_spell(REGROWTH, escort_id)
	else:
		await cast_live_spell(WRATH, threat)
	heal_next = not heal_next
	await create_timer(2.5).timeout

func nearby_threat(point: Vector3) -> int:
	var closest := 16.0
	var selected := 0
	for threat_name: String in THREATS:
		for unit: Node3D in units_named(threat_name):
			var area := unit.find_child("UnitPick", true, false)
			if area == null or unit.global_position.distance_to(player_position()) > 28.0:
				continue
			var id: int = area.get_meta("unit_server_id")
			var distance := unit.global_position.distance_to(point)
			if distance < closest and client.unit_alive(id):
				closest = distance
				selected = id
	return selected

func face_for_capture(actor: Node3D, file: String) -> bool:
	var to_actor := actor.global_position - player_position()
	await face_direction(atan2(to_actor.x, to_actor.z))
	await frames(12)
	if camera().is_position_behind(actor.global_position):
		fail("Actor is not in frame for " + file)
		return false
	return save_capture(file)
