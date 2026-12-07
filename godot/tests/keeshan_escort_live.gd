extends "res://tests/escort_quests_live.gd"

const KEESHAN_QUEST := 219
const GIVER_NAME := "Corporal Keeshan"
const KEESHAN_TITLE := "Missing In Action"
const SIT_GROUND := 97
const WALK := 4
const RUN := 5

func run_test() -> void:
	root.size = Vector2i(1920, 1080)
	if OS.get_environment("GODOT_TEST_SERVER") != "127.0.0.1:5949" or OS.get_environment("QF_SKIN") != "forever":
		fail("Keeshan fixture requires Forever and private UDP5949")
		return
	shots = OS.get_environment("QF_SHOTS").trim_suffix("/") + "/"
	DirAccess.make_dir_recursive_absolute(shots)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var error: String = client.connect_account(OS.get_environment("GODOT_TEST_SERVER"), OS.get_environment("QF_ACCOUNT"), PASSWORD, false)
	if error != "":
		fail(error)
		return
	if await enter_world() and await check_skin() and await accept_keeshan() and await follow_keeshan():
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
		if not await follow_escort(actor):
			return false
		await create_timer(0.15).timeout
	await capture("timeout.png")
	fail("No authoritative completion of quest 219 within 900s")
	return false

func face_for_capture(actor: Node3D, file: String) -> bool:
	var to_actor := actor.global_position - player_position()
	await face_direction(atan2(to_actor.x, to_actor.z))
	await frames(12)
	if camera().is_position_behind(actor.global_position):
		fail("Actor is not in frame for " + file)
		return false
	return save_capture(file)
