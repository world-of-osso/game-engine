extends SceneTree

const VIEWPORT_SIZE := Vector2i(1920, 1080)
const CATEGORY_ROW_SIZE := Vector2(175.0, 20.0)
const CATEGORY_ROW_STRIDE := 22.0
var ui: Node

func _initialize() -> void:
	call_deferred("run_test")

func run_test() -> void:
	root.content_scale_size = Vector2i.ZERO
	root.size = VIEWPORT_SIZE
	DisplayServer.window_set_size(VIEWPORT_SIZE)
	ui = ClassDB.instantiate("RegistryUi")
	root.add_child(ui)
	var error: String = ui.call("show_buttonfit_service_preview", "options:keybindings", true)
	if not error.is_empty():
		fail(error)
		return
	if not await settle():
		return

	if not art_is_visible("OptionsTabkeybindingsSelected"):
		fail("Keybindings is not the selected Options category")
		return
	if not art_is_visible("KeybindingSectionmovementSelected"):
		fail("Movement is not the selected binding section")
		return
	var graphics := category_control("OptionsTabgraphics")
	var sound := category_control("OptionsTabsound")
	if graphics == null or sound == null or not category_rows_match_retail(graphics, sound):
		return
	var movement := category_control("KeybindingSectionmovementButton")
	var camera := category_control("KeybindingSectioncameraButton")
	if movement == null or camera == null or not category_rows_match_retail(movement, camera):
		return

	await move_pointer(sound.get_global_rect().get_center())
	if not art_is_visible("OptionsTabsoundHover"):
		fail("Sound hover art is not visible")
		return
	if art_is_visible("OptionsTabkeybindingsHover"):
		fail("Selected Keybindings category also shows hover art")
		return
	if not await click_at(sound, bottom_right_inside(sound), "options_category:sound"):
		return

	await move_pointer(camera.get_global_rect().get_center())
	if not art_is_visible("KeybindingSectioncameraHover"):
		fail("Camera hover art is not visible")
		return
	if not await click_at(camera, bottom_right_inside(camera), "options_binding_section:camera"):
		return
	print("PASS: Forever category rows have Retail size, spacing, hover, selected art, and edge-click actions")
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
	ui.call("sync_input")
	await process_frame
	await process_frame

func click_at(control: Control, point: Vector2, expected: String) -> bool:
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
	var actual: String = ui.call("pop_action")
	if actual != expected:
		fail("Category edge click expected %s, received %s" % [expected, actual])
		return false
	return true

func category_control(name: String) -> Control:
	return ui.find_child(name, true, false) as Control

func art_is_visible(name: String) -> bool:
	var art := category_control(name)
	return art != null and art.is_visible_in_tree()

func settle() -> bool:
	for _frame in range(30):
		await process_frame
		await RenderingServer.frame_post_draw
	var image := root.get_texture().get_image()
	if image == null or image.is_empty() or image.get_size() != VIEWPORT_SIZE:
		fail("Options preview framebuffer is not 1920x1080")
		return false
	return true

func fail(message: String) -> void:
	push_error(message)
	quit(1)
