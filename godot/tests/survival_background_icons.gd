extends SceneTree
## Rendered debug fixture: launch with -- --screen charcreate (no --server).
## SURVIVAL_BG_CAPTURE_PATH optionally saves the full Forever picker row as a 3x PNG.

const SIZE := Vector2i(1280, 720)
const STARTUP_TIMEOUT_MS := 120000
const BACKGROUNDS := ["Medic", "Mechanic", "Hunter", "Builder", "Farmer", "Militia"]
const SIGNATURES := ["Triage:", "Field Repair:", "Track:", "Quick Brace:", "Forage:", "Steady Aim:"]

var completion = preload("res://tests/completion.gd").new(self, 8)
var client: Node
var ui: Node

func _initialize() -> void:
	call_deferred("run")

func run() -> void:
	Engine.max_fps = 60
	root.content_scale_size = Vector2i.ZERO
	root.size = SIZE
	root.notification(Node.NOTIFICATION_WM_MOUSE_ENTER)
	completion.finish(await check_picker())

func check_picker() -> bool:
	if not completion.step(await open_picker(), "standard and survival creation"):
		return false
	var next := control("CharCreateNext") as BaseButton
	if not completion.require(next != null and next.disabled, "Customize starts disabled"):
		return false
	if not check_selection("") or not completion.case_done():
		return false
	var previous := ""
	var row_y := -1.0
	var last_x := 0.0
	for index in BACKGROUNDS.size():
		var background: String = BACKGROUNDS[index]
		var prefix := "SurvivalBackground_" + background
		var button := control(prefix) as BaseButton
		var icon := control(prefix + "_Icon")
		var label := control(prefix + "_Label") as Label
		if not completion.require(button != null and button.is_visible_in_tree() and not button.disabled, prefix + " enabled"):
			return false
		if not completion.require(draws_texture(icon), prefix + " draws its icon"):
			return false
		if not completion.require(label != null and label.is_visible_in_tree() and label.text == background, prefix + " label"):
			return false
		var center := button.get_global_rect().get_center()
		if index == 0:
			row_y = center.y
		if not completion.require(is_equal_approx(center.y, row_y) and center.x > last_x, prefix + " in the ordered row"):
			return false
		last_x = center.x
		if not completion.step(await select_background(center, background, SIGNATURES[index], previous), prefix):
			return false
		if not completion.require(not next.disabled, background + " enables Customize") or not completion.case_done():
			return false
		previous = background
	move(Vector2(SIZE.x / 2.0, SIZE.y / 2.0))
	await frames()
	if not completion.require(not client.tooltip_state().visible, "tooltip hides off the row"):
		return false
	if not await capture_row():
		return false
	var next_center := next.get_global_rect().get_center()
	move(next_center)
	await process_frame
	await click(next_center)
	return completion.require(control("CharCreateNameInput") != null, "Customize opens") and completion.case_done()

func open_picker() -> bool:
	var args := OS.get_cmdline_user_args()
	var screen := args.find("--screen")
	if not completion.require(screen >= 0 and screen + 1 < args.size() and args[screen + 1] == "charcreate", "Pass --screen charcreate after --"):
		return false
	for argument in args:
		if argument == "--server" or argument.begins_with("--server="):
			return completion.fail("This fixture must stay offline")
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	# Cold runs initialize the local CASC resolver and customization catalogs.
	var deadline := Time.get_ticks_msec() + STARTUP_TIMEOUT_MS
	while Time.get_ticks_msec() < deadline:
		await process_frame
		ui = client.get_node_or_null("CharacterCreateUI")
		if ui != null:
			break
	if not completion.require(ui != null, "CharacterCreateUI did not mount after asset startup"):
		return false
	var error: String = client.preview_world_skin(true)
	if not completion.require(error.is_empty(), error):
		return false
	if not completion.require(control("ClassGrid") != null, "Standard retains its class grid"):
		return false
	error = client.preview_survival_creation()
	if not completion.require(error.is_empty(), error):
		return false
	await frames()
	return completion.require(control("ClassGrid") == null and control("SurvivalBackgroundPicker") != null, "backgrounds replace class buttons")

func select_background(at: Vector2, name: String, signature: String, previous: String) -> bool:
	move(at)
	await frames()
	var tooltip: Dictionary = client.tooltip_state()
	if not completion.require(tooltip.visible and tooltip.title == name and " ".join(tooltip.lines).contains(signature), name + " hover tooltip"):
		return false
	if not check_selection(previous):
		return false
	await click(at)
	return check_selection(name)

func check_selection(selected: String) -> bool:
	for background in BACKGROUNDS:
		var glow := control("SurvivalBackground_%s_Selected" % background)
		if not completion.require(glow != null and glow.is_visible_in_tree() == (selected == background), "selected %s, not %s" % [selected, background]):
			return false
	return true

func capture_row() -> bool:
	var output := OS.get_environment("SURVIVAL_BG_CAPTURE_PATH")
	if output.is_empty():
		return true
	var region := control("SurvivalBackgroundTitle").get_global_rect()
	for background in BACKGROUNDS:
		for part in ["Ring", "Label"]:
			region = region.merge(control("SurvivalBackground_%s_%s" % [background, part]).get_global_rect())
	await RenderingServer.frame_post_draw
	var image := root.get_texture().get_image().get_region(Rect2i(region.grow(8)).intersection(Rect2i(Vector2i.ZERO, root.size)))
	image.resize(image.get_width() * 3, image.get_height() * 3, Image.INTERPOLATE_NEAREST)
	return completion.require(image.save_png(output) == OK, "Save Forever background row to " + output)

func draws_texture(frame: Control) -> bool:
	if frame == null or not frame.is_visible_in_tree():
		return false
	for part in frame.find_children("*", "TextureRect", true, false):
		if part.is_visible_in_tree() and (part as TextureRect).texture != null:
			return true
	return false

func control(name: String) -> Control:
	return ui.find_child(name, true, false) as Control

func move(at: Vector2) -> void:
	var motion := InputEventMouseMotion.new()
	motion.position = at
	motion.global_position = at
	root.push_input(motion, true)

func click(at: Vector2) -> void:
	for pressed in [true, false]:
		var button := InputEventMouseButton.new()
		button.button_index = MOUSE_BUTTON_LEFT
		button.pressed = pressed
		button.position = at
		button.global_position = at
		root.push_input(button, true)
		await process_frame
	await frames()

func frames() -> void:
	for index in range(5):
		await process_frame
