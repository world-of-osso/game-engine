extends SceneTree

var client: Node
var character_name := ""
var expected_spec := 0
var expected_page := ""
var failed := false

func _initialize() -> void:
	call_deferred("run_fixture")

func run_fixture() -> void:
	root.size = Vector2i(1920, 1080)
	var server := OS.get_environment("TALENTS_TEST_SERVER")
	var credentials_path := OS.get_environment("TALENTS_CREDENTIALS_FILE")
	character_name = OS.get_environment("TALENTS_TEST_CHARACTER")
	expected_spec = int(OS.get_environment("TALENTS_EXPECTED_SPEC"))
	expected_page = OS.get_environment("TALENTS_EXPECTED_PAGE")
	if server.is_empty() or credentials_path.is_empty() or character_name.is_empty():
		fail("TALENTS_TEST_SERVER, TALENTS_CREDENTIALS_FILE and TALENTS_TEST_CHARACTER are required")
		return
	if expected_spec <= 0 or expected_page not in ["initial", "tree"]:
		fail("TALENTS_EXPECTED_SPEC and TALENTS_EXPECTED_PAGE must select a valid case")
		return
	var file := FileAccess.open(credentials_path, FileAccess.READ)
	if file == null:
		fail("Could not read private credentials file")
		return
	var credentials: Variant = JSON.parse_string(file.get_as_text())
	file.close()
	if typeof(credentials) != TYPE_DICTIONARY:
		fail("Private credentials file must contain a JSON object")
		return
	var username := str(credentials.get("username", ""))
	var password := str(credentials.get("password", ""))
	if username.is_empty() or password.is_empty():
		fail("Private credentials file has empty fields")
		return

	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var error: String = client.connect_account(server, username, password, false)
	if not error.is_empty():
		fail("Private account connection failed: " + error)
		return
	if not await enter_world():
		return
	if not await wait_for(func(): return int(client.spells_state().get("spec", 0)) == expected_spec,
			30000, "expected active specialization"):
		return
	if str(client.account_state().get("ui_skin", "")) != "Forever":
		fail("Client did not select the Forever skin")
		return
	print("TALENTS_LIVE_SPEC spec=%d skin=Forever" % expected_spec)
	await press(KEY_N)
	if not await wait_for(func(): return bool(client.spells_state().get("spellbook_open", false)),
		10000, "Talents window"):
		return
	if expected_page == "initial":
		assert_initial_page()
	else:
		assert_playable_page()
	if failed:
		return
	print("TALENTS_LIVE_PASS spec=%d page=%s" % [expected_spec, expected_page])
	client.free()
	quit(0)

func enter_world() -> bool:
	var deadline := Time.get_ticks_msec() + 20000
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var state: Dictionary = client.account_state()
		if state.get("screen") == "CharacterSelect" and int(state.get("character_count", 0)) > 0:
			break
	var ui: Node = client.get_node_or_null("CharacterSelectUI")
	if ui == null:
		fail("Character Select did not open")
		return false
	var card: Control = ui.find_child("CharCard_0", true, false) as Control
	if card == null:
		fail("Character card is missing")
		return false
	await click(card)
	var selected: Node = ui.find_child("CharSelectCharacterName", true, false)
	if selected == null or str(selected.get("text")) != character_name:
		fail("The selected character does not match the test character")
		return false
	var enter_button: Control = client.find_child("EnterWorld", true, false) as Control
	if enter_button == null or not enter_button.is_visible_in_tree():
		fail("Enter World button is not visible")
		return false
	await click(enter_button)
	if failed:
		return false
	return await wait_for(func():
		var state: Dictionary = client.account_state()
		return state.get("screen") == "InWorld" and bool(state.get("world_attached", false)),
		120000, "InWorld")

func assert_initial_page() -> void:
	var context: Node = client.find_child("TalentsContext", true, false)
	if context == null or str(context.get("text")) != "Talents unlock at level 10":
		fail("Initial specialization did not show its unlock message")
		return
	var background: Node = client.find_child("TalentSpecBackground", true, false)
	if background != null and background.is_visible_in_tree():
		fail("Initial specialization drew spec talent art")

func assert_playable_page() -> void:
	var background: Node = client.find_child("TalentSpecBackground", true, false)
	if background == null or not background.is_visible_in_tree():
		fail("Playable specialization did not draw its talent background")
		return
	var name: Node = client.find_child("TalentSpecName", true, false)
	if name == null or str(name.get("text")) != "Elemental":
		fail("Playable Shaman page did not show Elemental")

func wait_for(predicate: Callable, timeout_ms: int, description: String) -> bool:
	var deadline := Time.get_ticks_msec() + timeout_ms
	while Time.get_ticks_msec() < deadline:
		await process_frame
		if predicate.call():
			return true
	fail("Timed out waiting for " + description)
	return false

func click(control: Control) -> void:
	if not control.is_visible_in_tree():
		fail("Cannot click a hidden control")
		return
	var point := control.get_global_rect().get_center()
	await move_mouse(point)
	for pressed in [true, false]:
		var event := InputEventMouseButton.new()
		event.position = point
		event.global_position = point
		event.button_index = MOUSE_BUTTON_LEFT
		event.pressed = pressed
		event.button_mask = MOUSE_BUTTON_MASK_LEFT if pressed else 0
		root.push_input(event, true)
		await process_frame
	await wait_frames(3)

func move_mouse(point: Vector2) -> void:
	var motion := InputEventMouseMotion.new()
	motion.position = point
	motion.global_position = point
	root.push_input(motion, true)
	Input.warp_mouse(point)
	await wait_frames(2)

func wait_frames(count: int) -> void:
	for frame in range(count):
		await process_frame

func press(code: Key) -> void:
	for pressed in [true, false]:
		var event := InputEventKey.new()
		event.keycode = code
		event.physical_keycode = code
		event.pressed = pressed
		root.push_input(event, true)
		await process_frame

func fail(message: String) -> void:
	failed = true
	var spec := 0
	var open := false
	var screen := "unavailable"
	var skin := "unavailable"
	if is_instance_valid(client):
		var state: Dictionary = client.spells_state()
		var account: Dictionary = client.account_state()
		spec = int(state.get("spec", 0))
		open = bool(state.get("spellbook_open", false))
		screen = str(account.get("screen", ""))
		skin = str(account.get("ui_skin", ""))
	push_error("Talents live fixture: %s; screen=%s spec=%d skin=%s spellbook_open=%s" % [message, screen, spec, skin, open])
	quit(1)
