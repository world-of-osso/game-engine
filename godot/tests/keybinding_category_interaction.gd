extends "res://tests/startup_game_menu.gd"

const VIEWPORT_SIZE := Vector2i(1920, 1080)
const CATEGORY_ROW_SIZE := Vector2(175.0, 20.0)
const CATEGORY_ROW_STRIDE := 22.0
const CATEGORY_WAIT_MS := 5000

func run_test() -> void:
	root.content_scale_size = Vector2i.ZERO
	root.size = VIEWPORT_SIZE
	DisplayServer.window_set_size(VIEWPORT_SIZE)
	var client: Node = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	if not await wait_for_startup_menu(client):
		return
	var graphics := await wait_for_control(client, "OptionsTabgraphics")
	if graphics == null:
		return
	var sound := await wait_for_control(client, "OptionsTabsound")
	if sound == null:
		return
	if not category_rows_match_retail(graphics, sound):
		return
	if not await wait_for_visibility(client, "OptionsTabgraphicsSelected", true):
		return

	await move_pointer(sound.get_global_rect().get_center())
	if not await wait_for_visibility(client, "OptionsTabsoundHover", true):
		return
	if not await click_at(sound, bottom_right_inside(sound)):
		return
	if not await wait_for_visibility(client, "OptionsTabsoundSelected", true):
		return
	if await is_visible(client, "OptionsTabgraphicsSelected"):
		fail("Sound selection left Graphics art active")
		return

	var keybindings := await wait_for_control(client, "OptionsTabkeybindings")
	if keybindings == null:
		return
	if not await click_at(keybindings, bottom_right_inside(keybindings)):
		return
	if not await wait_for_visibility(client, "OptionsTabkeybindingsSelected", true):
		return

	var movement := await wait_for_control(client, "KeybindingSectionmovementButton")
	if movement == null:
		return
	var camera := await wait_for_control(client, "KeybindingSectioncameraButton")
	if camera == null:
		return
	if not await wait_for_visibility(client, "KeybindingSectionmovementSelected", true):
		return
	if not category_rows_match_retail(movement, camera):
		return
	await move_pointer(camera.get_global_rect().get_center())
	if not await wait_for_visibility(client, "KeybindingSectioncameraHover", true):
		return
	if not await click_at(camera, bottom_right_inside(camera)):
		return
	if not await wait_for_visibility(client, "KeybindingSectioncameraSelected", true):
		return
	if is_visible(client, "KeybindingSectionmovementSelected"):
		fail("Camera selection left Movement art active")
		return
	print("PASS: Options categories and keybinding sections expose Retail row size, spacing, hover, selection, and edge clicks")
	quit(0)

func category_rows_match_retail(first: Control, second: Control) -> bool:
	var first_rect := first.get_global_rect()
	var second_rect := second.get_global_rect()
	if first_rect.size != CATEGORY_ROW_SIZE or second_rect.size != CATEGORY_ROW_SIZE:
		fail("Category hit target differs from 175x20: %s, %s" % [first_rect.size, second_rect.size])
		return false
	var stride := second_rect.position.y - first_rect.position.y
	if not is_equal_approx(stride, CATEGORY_ROW_STRIDE):
		fail("Category rows are not separated by the Retail 2px gap: %s" % stride)
		return false
	return true

func bottom_right_inside(control: Control) -> Vector2:
	var rect := control.get_global_rect()
	return rect.position + rect.size - Vector2.ONE

func move_pointer(point: Vector2) -> void:
	var motion := InputEventMouseMotion.new()
	motion.position = point
	motion.global_position = point
	root.push_input(motion, true)
	await process_frame
	await process_frame

func click_at(control: Control, point: Vector2) -> bool:
	if not control.get_global_rect().has_point(point):
		fail("Click point is outside category hit target")
		return false
	await move_pointer(point)
	for pressed in [true, false]:
		var event := InputEventMouseButton.new()
		event.position = point
		event.global_position = point
		event.button_index = MOUSE_BUTTON_LEFT
		event.pressed = pressed
		root.push_input(event, true)
		await process_frame
	return true

func option_control(client: Node, name: String) -> Control:
	var menu := client.get_node_or_null("GameMenuUI")
	return menu.find_child(name, true, false) as Control if menu != null else null

func wait_for_control(client: Node, name: String) -> Control:
	var deadline := Time.get_ticks_msec() + CATEGORY_WAIT_MS
	while Time.get_ticks_msec() < deadline:
		var control := option_control(client, name)
		if control != null and control.is_visible_in_tree():
			return control
		await process_frame
	fail("Timed out waiting for visible category control: " + name)
	return null

func wait_for_visibility(client: Node, name: String, expected: bool) -> bool:
	var deadline := Time.get_ticks_msec() + CATEGORY_WAIT_MS
	while Time.get_ticks_msec() < deadline:
		var control := option_control(client, name)
		if control != null and control.is_visible_in_tree() == expected:
			return true
		await process_frame
	fail("Timed out waiting for %s visibility=%s" % [name, expected])
	return false

func is_visible(client: Node, name: String) -> bool:
	var control := option_control(client, name)
	return control != null and control.is_visible_in_tree()
