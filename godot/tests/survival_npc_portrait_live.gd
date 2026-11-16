extends SceneTree

## Survival NPC portrait through the recruit transition, against a private server.
## Requires GODOT_TEST_SERVER, PORTRAIT_ACCOUNT, PORTRAIT_CHARACTER, PORTRAIT_ADMIN,
## GAME_ENGINE_CLI, and optional PORTRAIT_SHOTS.

const PASSWORD := "fbtest"
const NPC_NAME := "Transient"
const NPC_ENTRY := "42383"
const TRUST_NPC := "Gryan Stoutmantle"
const TRUST_MISSION := "Fuel for the Hill"
const QUEST_PORTRAIT := "QuestFramePortrait"
const RECRUIT_OPTION := "GossipOption2130706433Text"
const DISMISS_OPTION := "GossipOption2130706435Text"
const FRAME_CLOSE := "QuestFrameCloseButton"
const SUPPLY_OPTION := "GossipOption2130706434Text"
const MAX_PORTRAIT_DIFFERENCE := 0.01

var client: Node
var character := ""
var shots := "/tmp/claude/survival-npc-portrait/"

func _initialize() -> void:
	Engine.max_fps = 60
	call_deferred("run_test")

func run_test() -> void:
	root.size = Vector2i(1280, 720)
	var server := OS.get_environment("GODOT_TEST_SERVER")
	var account := OS.get_environment("PORTRAIT_ACCOUNT")
	character = OS.get_environment("PORTRAIT_CHARACTER")
	var admin := OS.get_environment("PORTRAIT_ADMIN")
	if (
		server == ""
		or account == ""
		or character == ""
		or admin == ""
		or OS.get_environment("GAME_ENGINE_CLI") == ""
	):
		fail(
			"GODOT_TEST_SERVER, PORTRAIT_ACCOUNT, PORTRAIT_CHARACTER, PORTRAIT_ADMIN and GAME_ENGINE_CLI are required"
		)
		return
	if OS.get_environment("PORTRAIT_SHOTS") != "":
		shots = OS.get_environment("PORTRAIT_SHOTS")
	if not shots.ends_with("/"):
		shots += "/"
	DirAccess.make_dir_recursive_absolute(shots)
	OS.set_environment("GAME_SERVER_ADMIN_SOCKET", "/tmp/game-server-admin-5856.sock")
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var error = client.connect_account(server, account, PASSWORD, false)
	if error != "":
		fail("Fixture connection: " + error)
		return
	if not await enter_world():
		return

	if not await earn_recruit_trust():
		return
	# If Transient is already recruited, dismiss them so the test can compare the same model
	# while travelling and after the next recruit.
	if not await talk_to_bot():
		return
	if control("QuestFrameUI", DISMISS_OPTION) != null:
		await click_control(control("QuestFrameUI", DISMISS_OPTION))
		await wait_frames(10)
		await close_dialog()
		if not await talk_to_bot():
			return

	if control("QuestFrameUI", RECRUIT_OPTION) == null:
		fail("Transient does not offer Recruit: " + str(client.quest_state()))
		return
	var travelling: Dictionary = await portrait_state("travel-before-recruit")
	if travelling.is_empty():
		return
	await capture("07-portrait-before-recruit.png")
	await click_control(control("QuestFrameUI", RECRUIT_OPTION))
	await wait_frames(12)
	await close_dialog()
	if not await talk_to_bot():
		return
	if control("QuestFrameUI", RECRUIT_OPTION) != null:
		fail("Transient still offers Recruit after recruitment: " + str(client.quest_state()))
		return
	if control("QuestFrameUI", SUPPLY_OPTION) == null:
		fail("Transient's recruited options are missing: " + str(client.quest_state()))
		return
	var recruited: Dictionary = await portrait_state("recruited")
	if recruited.is_empty():
		return
	var appearance_before := str(travelling.get("appearance", ""))
	var appearance_after := str(recruited.get("appearance", ""))
	if appearance_before != appearance_after:
		fail("Recruit changed Transient's portrait appearance: %s -> %s" % [appearance_before, appearance_after])
		return
	var difference := image_difference(
		travelling.get("image") as Image,
		recruited.get("image") as Image,
	)
	print("FIXTURE SURVIVAL_NPC_PORTRAIT before=%s after=%s image_difference=%.6f" % [appearance_before, appearance_after, difference])
	if difference > MAX_PORTRAIT_DIFFERENCE:
		fail("Transient's rendered portrait changed across recruitment although its model appearance did not (difference %.6f)" % difference)
		return
	await capture("07-recruited-at-base.png")
	print("FIXTURE SURVIVAL_NPC_PORTRAIT_DONE")
	client.free()
	quit(0)

func portrait_state(stage: String) -> Dictionary:
	if not await wait_until(
		func():
			var state: Dictionary = client.unit_portrait_state(QUEST_PORTRAIT)
			return state.get("model_shown", false) and state.get("mask_loaded", false) and not state.get("pending", true),
		10000,
		"QuestFrame NPC portrait at " + stage,
	):
		return {}
	await wait_frames(2)
	await RenderingServer.frame_post_draw
	var state: Dictionary = client.unit_portrait_state(QUEST_PORTRAIT)
	var image: Image = state.get("image")
	if image == null or image.is_empty():
		fail("QuestFrame NPC portrait has no rendered image at %s: %s" % [stage, state])
		return {}
	var summary := state.duplicate()
	summary.erase("image")
	print("FIXTURE SURVIVAL_NPC_PORTRAIT_STATE stage=%s state=%s" % [stage, summary])
	return state

func earn_recruit_trust() -> bool:
	var output := []
	var admin := OS.get_environment("PORTRAIT_ADMIN")
	var code := OS.execute(admin, ["grant-item", character, "9061", "6"], output, true)
	if code != 0:
		fail("Could not grant Fuel for the Hill test items: %s" % [output])
		return false
	if not await teleport([0, -10508.8, 1045.23, 60.52]):
		return false
	for _mission_index in range(2):
		if not await ensure_npc_dialog(TRUST_NPC):
			return false
		if not await complete_trust_mission():
			return false
	await close_dialog()
	return true

func complete_trust_mission() -> bool:
	if not await wait_until(
		func():
			var title := control("QuestFrameUI", "QuestTitleButton1Text") as Label
			return title != null and title.text.contains(TRUST_MISSION),
		10000,
		"Fuel for the Hill in Gryan's greeting",
	):
		return false
	await click_control(control("QuestFrameUI", "QuestTitleButton1Text"))
	if not await wait_until(
		func():
			return (
				control("QuestFrameUI", "QuestFrameAcceptButton") != null
				or control("QuestFrameUI", "QuestFrameCompleteButton") != null
			),
		10000,
		"mission detail action",
	):
		return false
	if control("QuestFrameUI", "QuestFrameAcceptButton") != null:
		await click_control(control("QuestFrameUI", "QuestFrameAcceptButton"))
		if not await ensure_npc_dialog(TRUST_NPC):
			return false
		if not await wait_until(
			func(): return control("QuestFrameUI", "QuestTitleButton1Text") != null,
			10000,
			"accepted mission greeting",
		):
			return false
		await click_control(control("QuestFrameUI", "QuestTitleButton1Text"))
	if not await wait_until(
		func(): return control("QuestFrameUI", "QuestFrameCompleteButton") != null,
		10000,
		"mission complete button",
	):
		return false
	await click_control(control("QuestFrameUI", "QuestFrameCompleteButton"))
	if not await wait_until(
		func(): return control("QuestFrameUI", "QuestFrameCompleteQuestButton") != null,
		10000,
		"mission reward button",
	):
		return false
	await click_control(control("QuestFrameUI", "QuestFrameCompleteQuestButton"))
	if not await ensure_npc_dialog(TRUST_NPC):
		return false
	return await wait_until(
		func(): return control("QuestFrameUI", "QuestTitleButton1Text") != null,
		10000,
		"greeting after mission completion",
	)

func ensure_npc_dialog(npc_name: String) -> bool:
	var state: Dictionary = client.quest_state()
	if state.frame_open and state.npc_name == npc_name and quest_frame_visible():
		return true
	if quest_frame_visible():
		await close_dialog()
	return await interact_with_npc(npc_name)

func quest_frame_visible() -> bool:
	var frame := client.get_node_or_null("QuestFrameUI") as Control
	return frame != null and frame.is_visible_in_tree()

func talk_to_bot() -> bool:
	for attempt in range(10):
		var bot := server_bot_position()
		if bot == Vector3.INF:
			return false
		# Admin `npc-info` uses Bevy (x, height, -WoW-y); teleport takes WoW coordinates.
		if not await teleport([0, bot.x + 0.8, -bot.z, bot.y + 0.3], 2):
			return false
		if await interact_with_npc(NPC_NAME):
			return true
		print("Transient interact attempt %d failed" % [attempt + 1])
		await wait_frames(45)
	fail("Could not open Transient's dialog after 10 attempts")
	return false

func interact_with_npc(npc_name: String) -> bool:
	var cli := OS.get_environment("GAME_ENGINE_CLI")
	var socket := "/tmp/game-engine-%d.sock" % OS.get_process_id()
	var thread := Thread.new()
	var interaction := Callable(self, "run_npc_interaction").bind(cli, socket, npc_name)
	var start_error := thread.start(interaction)
	if start_error != OK:
		fail("Could not start %s interaction: %s" % [npc_name, start_error])
		return false
	while thread.is_alive():
		await process_frame
	var result: Array = thread.wait_to_finish()
	if result[0] != 0:
		print("Interaction with %s failed: %s" % [npc_name, result])
		return false
	for frame_index in range(300):
		await process_frame
		var dialog: Dictionary = client.quest_state()
		if dialog.frame_open and dialog.npc_name == npc_name and quest_frame_visible():
			return true
	return false

func run_npc_interaction(cli: String, socket: String, npc_name: String) -> Array:
	var output := []
	var args := ["--socket", socket, "quest", "interact", "--npc", npc_name]
	var code := OS.execute(cli, args, output, true)
	return [code, output]

func server_bot_position() -> Vector3:
	var output := []
	var admin := OS.get_environment("PORTRAIT_ADMIN")
	var code := OS.execute(admin, ["npc-info", "0", "2147483649", NPC_ENTRY], output, true)
	if code != 0 or output.is_empty():
		fail("Admin npc-info failed for Transient: %s" % [output])
		return Vector3.INF
	var regex := RegEx.new()
	regex.compile("at Some\\(\\[(-?[0-9.]+), (-?[0-9.]+), (-?[0-9.]+)\\]\\)")
	var matched := regex.search("\n".join(output))
	if matched == null:
		fail("npc-info returned no position for Transient: %s" % [output])
		return Vector3.INF
	return Vector3(
		matched.get_string(1).to_float(),
		matched.get_string(2).to_float(),
		matched.get_string(3).to_float(),
	)

func close_dialog() -> void:
	if not client.quest_state().frame_open or not quest_frame_visible():
		return
	var close := control("QuestFrameUI", FRAME_CLOSE)
	if close != null and close.is_visible_in_tree():
		await click_control(close)
	else:
		await press(KEY_ESCAPE)
	await wait_until(
		func(): return not client.quest_state().frame_open,
		5000,
		"QuestFrame close",
	)

func teleport(spawn: Array, settle_frames := 60) -> bool:
	var output := []
	var args := ["teleport", character] + spawn.map(func(value): return str(value))
	var code := OS.execute(OS.get_environment("PORTRAIT_ADMIN"), args, output, true)
	if code != 0:
		fail("Teleport failed: %s" % [output])
		return false
	var at := Vector2(spawn[1], spawn[2])
	var arrived := func():
		var state: Dictionary = client.account_state()
		var position = state.local_player_position
		return position != null and Vector2(position.x, -position.z).distance_to(at) < 5.0
	if not await wait_until(arrived, 15000, "teleport to Transient"):
		return false
	await wait_frames(settle_frames)
	return true

func enter_world() -> bool:
	var deadline := Time.get_ticks_msec() + 60000
	var ui = null
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var state: Dictionary = client.account_state()
		ui = client.get_node_or_null("CharacterSelectUI")
		if state.reply_received and state.screen == "CharacterSelect" and ui != null:
			break
	if ui == null:
		fail("No character select: " + str(client.account_state()))
		return false
	var mode_button := ui.find_child("GameModeButton_100001", true, false) as Control
	if mode_button == null or not mode_button.is_visible_in_tree() or mode_button.size.x <= 0.0:
		var mode_tab := ui.find_child("CharSelectModeTab", true, false) as Control
		if mode_tab == null:
			fail("Character select has no MODE tab")
			return false
		await click_control(mode_tab)
		if not await wait_until(
			func():
				var button := ui.find_child("GameModeButton_100001", true, false) as Control
				return button != null and button.is_visible_in_tree() and button.size.x > 0.0,
			15000,
			"visible survival mode option",
		):
			fail("Mode drawer did not show Survival: " + str(client.account_state()))
			return false
		mode_button = ui.find_child("GameModeButton_100001", true, false) as Control
	await click_control(mode_button)
	if not await wait_until(
		func():
			var card := ui.find_child("CharCard_0Name", true, false) as Label
			return card != null and card.text == character,
		30000,
		"survival character card",
	):
		fail("Survival character not listed: " + str(client.account_state()))
		return false
	await click_control(ui.find_child("CharCard_0", true, false) as Control)
	await wait_frames(10)
	var enter_button := ui.find_child("EnterWorld", true, false) as Button
	if enter_button == null or enter_button.disabled:
		fail("Survival character cannot enter the world: " + str(client.account_state()))
		return false
	enter_button.emit_signal("pressed")
	return await wait_until(
		func(): return client.account_state().screen == "InWorld" and client.account_state().local_player_position != null,
		300000,
		"world entry",
	)

func control(parent_name: String, name: String) -> Control:
	var parent := client.get_node_or_null(parent_name)
	return parent.find_child(name, true, false) as Control if parent != null else null

func click_control(target: Control) -> void:
	await click_point(target.get_global_rect().get_center(), MOUSE_BUTTON_LEFT)

func click_point(point: Vector2, button: MouseButton) -> void:
	var motion := InputEventMouseMotion.new()
	motion.position = point
	motion.global_position = point
	root.push_input(motion, true)
	for pressed in [true, false]:
		var event := InputEventMouseButton.new()
		event.position = point
		event.global_position = point
		event.button_index = button
		event.pressed = pressed
		root.push_input(event, true)
		await process_frame
	await wait_frames(3)

func press(code: Key) -> void:
	for pressed in [true, false]:
		var event := InputEventKey.new()
		event.keycode = code
		event.physical_keycode = code
		event.pressed = pressed
		root.push_input(event, true)
		await wait_frames(2)

func wait_until(predicate: Callable, timeout_ms: int, what: String) -> bool:
	var deadline := Time.get_ticks_msec() + timeout_ms
	while Time.get_ticks_msec() < deadline:
		await process_frame
		if predicate.call():
			return true
	fail("Timed out waiting for %s: %s" % [what, client.target_state()])
	return false

func image_difference(first: Image, second: Image) -> float:
	var other := second.duplicate() as Image
	other.resize(first.get_width(), first.get_height())
	var total := 0.0
	for y in range(first.get_height()):
		for x in range(first.get_width()):
			var a := first.get_pixel(x, y)
			var b := other.get_pixel(x, y)
			total += absf(a.r - b.r) + absf(a.g - b.g) + absf(a.b - b.b) + absf(a.a - b.a)
	return total / float(4 * first.get_width() * first.get_height())

func capture(file: String) -> void:
	await RenderingServer.frame_post_draw
	var image := root.get_texture().get_image()
	var result := image.save_png(shots + file)
	if result != OK:
		fail("Could not save %s: %s" % [file, result])

func wait_frames(count: int) -> void:
	for frame_index in range(count):
		await process_frame

func fail(message: String) -> void:
	push_error(message)
	root.get_texture().get_image().save_png(shots + "fail.png")
	quit(1)
