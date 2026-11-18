extends SceneTree

# Real-server game mode drawer closing (docs/specs/game-mode-select.md) through the
# GameClient input route: Escape closes it (GameModeFrameMixin:OnKeyDown); a press inside
# the drawer keeps it open; a press outside the MODE button and drawer closes it and still
# reaches its target (CharacterSelectNavBarMixin GLOBAL_MOUSE_DOWN).
# Inputs: GODOT_TEST_SERVER, GODOT_TEST_ACCOUNT, GODOT_TEST_PASSWORD; the account needs a
# character in the current game mode.

const CharacterSelectReveal = preload("res://tests/character_select_reveal.gd")
const DisabledTooltip = preload("res://tests/game_mode_disabled_tooltip.gd")

var client: Node
var ui: Node
var failed := false

func _initialize() -> void:
	call_deferred("run")

func run() -> void:
	root.size = Vector2i(1280, 720)
	var server := OS.get_environment("GODOT_TEST_SERVER")
	var account := OS.get_environment("GODOT_TEST_ACCOUNT")
	var password := OS.get_environment("GODOT_TEST_PASSWORD")
	if server.is_empty() or account.is_empty() or password.is_empty():
		fail("GODOT_TEST_SERVER, GODOT_TEST_ACCOUNT and GODOT_TEST_PASSWORD are required")
		return
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var error: String = client.connect_account(server, account, password, false)
	if error != "":
		fail("Fixture connection: " + error)
		return
	if not await CharacterSelectReveal.wait_for_reveal(self, client, "CharCard_0"):
		fail("Character select did not reveal: " + str(client.account_state()))
		return
	ui = client.get_node("CharacterSelectUI")
	var skin_error: String = client.preview_world_skin(true)
	expect(skin_error.is_empty(), skin_error)
	await frames(2)

	# Escape closes the drawer and leaves character select as it was.
	await ensure_open()
	await key(KEY_ESCAPE)
	expect(not drawer_open(), "Escape closes the drawer")
	expect(screen() == "CharacterSelect", "Escape keeps character select, got " + screen())

	# A press inside the drawer (the current, standard mode's button) keeps it open.
	await ensure_open()
	await click(control("GameModeButton_8").get_global_rect().get_center())
	expect(drawer_open(), "A press inside the drawer keeps it open")

	# The MODE button toggles: its press is not an outside press.
	await click(control("CharSelectModeTab").get_global_rect().get_center())
	expect(not drawer_open(), "MODE closes the open drawer")
	await click(control("CharSelectModeTab").get_global_rect().get_center())
	expect(drawer_open(), "MODE opens the closed drawer")

	# A press on empty scene closes it.
	await click(Vector2(40, 360))
	expect(not drawer_open(), "A press outside closes the drawer")

	# Verify that GameClient, not just the drawer projection, shows the disabled tooltip.
	await ensure_open()
	var tooltip_error: String = await DisabledTooltip.check(self, client)
	expect(tooltip_error.is_empty(), tooltip_error)
	# Restore the server-fed drawer before the final input test.
	await key(KEY_ESCAPE)

	# An outside press is never consumed: it closes the drawer and still reaches its target.
	await ensure_open()
	await click(control("CreateChar").get_global_rect().get_center())
	expect(not drawer_open(), "The outside press closes the drawer")
	var deadline := Time.get_ticks_msec() + 10000
	while screen() != "CharacterCreate" and Time.get_ticks_msec() < deadline:
		await process_frame
	expect(screen() == "CharacterCreate", "The outside press reaches Create New Character, got " + screen())

	if failed:
		return
	print("PASS: game mode drawer closes on Escape and outside presses; inside presses keep it open")
	client.queue_free()
	quit(0)

func drawer_open() -> bool:
	if not is_instance_valid(ui):
		return false
	var drawer := ui.find_child("GameModeDrawer", true, false) as Control
	return drawer != null and drawer.is_visible_in_tree()

func screen() -> String:
	return str(client.account_state().screen)

func control(name: String) -> Control:
	var found := ui.find_child(name, true, false) as Control
	if found == null or not found.is_visible_in_tree():
		fail("Missing visible control " + name)
	return found

func ensure_open() -> void:
	if not drawer_open():
		await click(control("CharSelectModeTab").get_global_rect().get_center())
	expect(drawer_open(), "MODE opens the drawer")

func click(point: Vector2) -> void:
	var motion := InputEventMouseMotion.new()
	motion.position = point
	root.push_input(motion, true)
	await process_frame
	for pressed in [true, false]:
		var event := InputEventMouseButton.new()
		event.position = point
		event.button_index = MOUSE_BUTTON_LEFT
		event.pressed = pressed
		root.push_input(event, true)
		await process_frame
	await frames(3)

func key(code: Key) -> void:
	for pressed in [true, false]:
		var event := InputEventKey.new()
		event.keycode = code
		event.physical_keycode = code
		event.pressed = pressed
		root.push_input(event, true)
		await process_frame
	await frames(3)

func frames(count: int) -> void:
	for frame in range(count):
		await process_frame

func expect(condition: bool, message: String) -> void:
	if failed:
		return
	if condition:
		print("ok: " + message)
	else:
		fail(message)

func fail(message: String) -> void:
	if failed:
		return
	failed = true
	push_error("FAIL: " + message)
	print("FAIL: " + message)
	if client != null:
		client.queue_free()
	quit(1)
