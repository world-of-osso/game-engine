extends "res://tests/world_merchant_flow.gd"

# Private realm: one standard character and one Human Militia survivor on
# GODOT_TEST_ACCOUNT. Optional PANEL_SHOTS saves native Forever evidence.
const SURVIVAL_MODE_BUTTON := "GameModeButton_100001"
const BOOK_UI := "SpellBookUI"
const BAR_UI := "MainActionBarUI"
const MILITIA_ABILITIES := {
	"Shove": "Shove", "AimedShot": "Aimed Shot", "Bandage": "Bandage",
	"Sprint": "Sprint", "Barricade": "Barricade", "Dodge": "Dodge",
	"SteadyAim": "Steady Aim",
}

func run_test() -> void:
	if not await connect_fixture():
		return
	if not await enter_mode(true):
		return
	if not await prepare_living_survivor():
		return
	if not await check_survival_book():
		return
	print("PASS: Forever Survival spellbook lists and explains the Militia's known abilities; drag places Sprint and its button toggles Sprint")
	client.free()
	quit(0)

func connect_fixture() -> bool:
	root.size = Vector2i(1600, 900)
	var server := OS.get_environment("GODOT_TEST_SERVER")
	var user := OS.get_environment("GODOT_TEST_ACCOUNT")
	var password := OS.get_environment("GODOT_TEST_PASSWORD")
	if not server.begins_with("127.0.0.1:") or server == "127.0.0.1:5000" or user.is_empty() or password.is_empty():
		fail("Set a private GODOT_TEST_SERVER and disposable account credentials")
		return false
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var error: String = client.preview_world_skin(true)
	if error.is_empty():
		error = client.connect_account(server, user, password, false)
	if not error.is_empty():
		fail(error)
		return false
	return await until(func(): return shown_control("CharacterSelectUI", "CharSelectModeTab") != null, "character-select MODE button", WORLD_WAIT_MS)

func enter_mode(survival: bool) -> bool:
	var roster := "CharacterSelectUI"
	if survival:
		if shown_control(roster, SURVIVAL_MODE_BUTTON) == null:
			await click_control(shown_control(roster, "CharSelectModeTab"), MOUSE_BUTTON_LEFT)
		if not await until(func(): return shown_control(roster, SURVIVAL_MODE_BUTTON) != null, "Survival mode button", WORLD_WAIT_MS):
			return false
		await click_control(shown_control(roster, SURVIVAL_MODE_BUTTON), MOUSE_BUTTON_LEFT)
		if not await until(func():
			var card := shown_control(roster, "CharCard_0")
			if card == null:
				return false
			for label in card.find_children("*", "Label", true, false):
				if "Militia" in label.text:
					return true
			return false,
			"Militia on the survival roster", WORLD_WAIT_MS):
			return false
	if not await until(func(): return shown_control(roster, "EnterWorld") != null, "Enter World", WORLD_WAIT_MS):
		return false
	await click_control(shown_control(roster, "EnterWorld"), MOUSE_BUTTON_LEFT)
	return await until(func():
		var state: Dictionary = client.account_state()
		return state.screen == "InWorld" and state.gameplay_input_allowed and state.ui_skin == "Forever",
		"playable Forever world", WORLD_WAIT_MS)

# A previous run can leave this private character dead when it reconnects.
func prepare_living_survivor() -> bool:
	if not await until(func(): return release_button() != null or not stamina_max().is_empty(), "living survivor or Death prompt", 30000):
		return false
	var release := release_button()
	if release:
		await click_control(release, MOUSE_BUTTON_LEFT)
	return await until(func(): return not stamina_max().is_empty() and release_button() == null, "living Militia survivor", 30000)

func release_button() -> Control:
	for label in client.find_children("StaticPopup*Text", "Label", true, false):
		if label.is_visible_in_tree() and "Release to the nearest graveyard?" in label.text:
			return client.find_child(str(label.name).trim_suffix("Text") + "Button1", true, false) as Control
	return null

func stamina_max() -> String:
	var text := shown_control("UnitFramesUI", "PlayerManaBarText") as Label
	var values := text.text.split(" / ") if text else PackedStringArray()
	return values[1] if values.size() == 2 else ""

func check_survival_book() -> bool:
	await tap(KEY_P)
	if not await until(func(): return client.spells_state().spellbook.size() == MILITIA_ABILITIES.size(), "seven known survival abilities"):
		return false
	for entry in client.spells_state().spellbook:
		var ability: String = entry.get("ability", "")
		if entry.name != MILITIA_ABILITIES.get(ability, ""):
			fail("Wrong survival spellbook row: " + str(entry))
			return false
		if not await until(func(): return rendered_icon(ability), "icon for " + ability):
			return false
	var sprint := shown_control(BOOK_UI, "SpellBookSurvivalItemSprintButton")
	await hover_point(sprint.get_global_rect().get_center())
	if not await until(func(): return tooltip_has("Sprint", "Run 35% faster"), "Sprint spellbook tooltip"):
		return false
	if not await save_crop(shown_control(BOOK_UI, "SpellBookRoot").get_global_rect(), "survival-spellbook-3x.png"):
		return false
	await click_control(sprint, MOUSE_BUTTON_LEFT)
	if not await until(func(): return shown_control(BAR_UI, "ActionButton4CheckedTexture") != null, "server-confirmed Sprint toggle from the book"):
		return false
	await click_control(sprint, MOUSE_BUTTON_LEFT)
	if not await until(func(): return shown_control(BAR_UI, "ActionButton4CheckedTexture") == null, "Sprint turned off"):
		return false

	return await check_spellbook_drag()

func check_spellbook_drag() -> bool:
	# Give slot 9 a different ability first so a persisted Sprint cannot satisfy the test.
	if not await assign_slot_nine("Dodge"):
		return false
	await tap(KEY_P)
	if not await until(func(): return shown_control(BOOK_UI, "SpellBookSurvivalItemSprintButton") != null, "reopened Survival book"):
		return false
	if not await assign_slot_nine("Sprint"):
		return false
	var slot := shown_control(BAR_UI, "ActionButton9")
	await click_control(slot, MOUSE_BUTTON_LEFT)
	if not await until(func(): return shown_control(BAR_UI, "ActionButton9CheckedTexture") != null, "server-confirmed Sprint toggle from the assigned button"):
		return false
	await click_control(slot, MOUSE_BUTTON_LEFT)
	return await until(func(): return shown_control(BAR_UI, "ActionButton9CheckedTexture") == null, "Sprint turned off from slot 9")

func assign_slot_nine(ability: String) -> bool:
	var source := shown_control(BOOK_UI, "SpellBookSurvivalItem%sButton" % ability)
	var slot := shown_control(BAR_UI, "ActionButton9")
	if not source or not slot or slot.get_global_rect().intersects(source.get_global_rect()):
		fail("Source or destination missing or overlapped: " + ability)
		return false
	await drag_between(source, slot)
	await tap(KEY_P)
	await hover_point(slot.get_global_rect().get_center())
	return await until(func(): return tooltip_has(ability), ability + " assigned to slot 9")

func rendered_icon(ability: String) -> bool:
	var icon := shown_control(BOOK_UI, "SpellBookSurvivalItem%sIcon" % ability)
	var part := icon.find_child("Part0", true, false) as TextureRect if icon else null
	return part != null and part.texture != null

func tooltip_has(title: String, description := "") -> bool:
	var tooltip: Dictionary = client.tooltip_state()
	return tooltip.visible and tooltip.title == title and (description.is_empty() or description in " ".join(tooltip.lines))

func drag_between(source: Control, destination: Control) -> void:
	var origin := source.get_global_rect().get_center()
	var target := destination.get_global_rect().get_center()
	await hover_point(origin)
	push_drag_button(origin, true)
	await frames(2)
	var motion := InputEventMouseMotion.new()
	motion.position = target
	motion.global_position = target
	motion.button_mask = MOUSE_BUTTON_MASK_LEFT
	root.push_input(motion, true)
	await frames(2)
	push_drag_button(target, false)
	await frames(3)

func push_drag_button(point: Vector2, down: bool) -> void:
	var event := InputEventMouseButton.new()
	event.position = point
	event.global_position = point
	event.button_index = MOUSE_BUTTON_LEFT
	event.pressed = down
	event.button_mask = MOUSE_BUTTON_MASK_LEFT if down else 0
	root.push_input(event, true)

func shown_control(host: String, control_name: String) -> Control:
	var ui := client.get_node_or_null(host)
	var control := ui.find_child(control_name, true, false) as Control if ui else null
	return control if control and control.is_visible_in_tree() else null

func until(predicate: Callable, what: String, timeout_ms: int = REPLY_WAIT_MS) -> bool:
	var deadline := Time.get_ticks_msec() + timeout_ms
	while Time.get_ticks_msec() < deadline:
		await process_frame
		if predicate.call():
			return true
	fail("Timed out waiting for " + what + ": " + str(client.account_state().status))
	return false

func save_crop(rect: Rect2, filename: String) -> bool:
	var output := OS.get_environment("PANEL_SHOTS")
	if output.is_empty():
		return true
	await RenderingServer.frame_post_draw
	var image := root.get_texture().get_image()
	var crop := image.get_region(Rect2i(rect).intersection(Rect2i(Vector2i.ZERO, image.get_size())))
	crop.resize(crop.get_width() * 3, crop.get_height() * 3, Image.INTERPOLATE_NEAREST)
	if crop.save_png(output.path_join(filename)) != OK:
		fail("Cannot save " + filename)
		return false
	return true
