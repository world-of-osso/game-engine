extends SceneTree

const Completion = preload("res://tests/completion.gd")
const TANK := "LFDQueueFrameRoleButtonTank"
const FIND_GROUP := "LFDQueueFrameFindGroupButton"
const DESCRIPTION := "Indicates that you are willing to protect allies from harm by ensuring that enemies are attacking you instead of them."
const REASON := "You cannot change roles while your queue request is pending."
const CROP_SCALE := 3
var completion: Completion

func _initialize() -> void:
	completion = Completion.new(self, 1)
	call_deferred("run")

func run() -> void:
	completion.finish(await capture_pending_role())

func capture_pending_role() -> bool:
	var directory := OS.get_environment("GODOT_FOLLOWER_ROLE_CAPTURES")
	if not completion.require(not directory.is_empty(), "GODOT_FOLLOWER_ROLE_CAPTURES required"):
		return false
	var finder = ClassDB.instantiate("RegistryUi")
	root.add_child(finder)
	var error: String = finder.show_follower_layout_preview(true, false)
	if not completion.require(error.is_empty(), error):
		return false
	await process_frame
	if not await begin_queue(finder):
		return false
	var role: Button = finder.find_child(TANK, true, false)
	if not completion.require(role != null and role.disabled, "pending Tank must be disabled"):
		return false
	var role_rect := role.get_global_rect()
	await click_at(role_rect.get_center())
	if not completion.require(finder.pop_action().is_empty(), "disabled Tank emitted a click action"):
		return false
	return await capture_tooltip(directory, finder, role_rect)

func begin_queue(finder: Node) -> bool:
	var find_group: Button = finder.find_child(FIND_GROUP, true, false)
	if not completion.require(find_group != null and not find_group.disabled, "Find Group must start enabled"):
		return false
	await click_at(find_group.get_global_rect().get_center())
	if not completion.require(finder.pop_action() == "follower:queue", "Find Group did not emit its queue action"):
		return false
	var error: String = finder.queue_follower_layout_preview()
	return completion.require(error.is_empty(), error)

func click_at(at: Vector2) -> void:
	var motion := InputEventMouseMotion.new()
	motion.position = at
	motion.global_position = at
	root.push_input(motion, true)
	for down in [true, false]:
		var click := InputEventMouseButton.new()
		click.position = at
		click.global_position = at
		click.button_index = MOUSE_BUTTON_LEFT
		click.pressed = down
		root.push_input(click, true)
	await process_frame

func capture_tooltip(directory: String, finder: Node, role: Rect2) -> bool:
	var tooltip_ui = ClassDB.instantiate("RegistryUi")
	root.add_child(tooltip_ui)
	var error: String = tooltip_ui.show_frame_tooltip_preview(finder, TANK, Vector2(root.size))
	if not completion.require(error.is_empty(), error):
		return false
	await process_frame
	await RenderingServer.frame_post_draw
	var frame: Control = tooltip_ui.find_child("TooltipFrame", true, false)
	if not completion.require(frame != null and frame.is_visible_in_tree(), "tooltip must be visible"):
		return false
	var tooltip := frame.get_global_rect()
	if not completion.require(is_equal_approx(tooltip.position.x, role.end.x), "tooltip must anchor to the role's right edge"):
		return false
	if not verify_text(tooltip_ui):
		return false
	var image := root.get_texture().get_image()
	var crop_rect := Rect2i(role.merge(tooltip).grow(8)).intersection(Rect2i(Vector2i.ZERO, image.get_size()))
	var crop := image.get_region(crop_rect)
	crop.resize(crop.get_width() * CROP_SCALE, crop.get_height() * CROP_SCALE, Image.INTERPOLATE_NEAREST)
	if not completion.require(image.save_png(directory.path_join("forever-disabled-role.png")) == OK, "save native capture"):
		return false
	if not completion.require(crop.save_png(directory.path_join("forever-disabled-role-3x.png")) == OK, "save 3x crop"):
		return false
	print("CAPTURE role=", role, " tooltip=", tooltip, " crop=", crop_rect)
	return completion.case_done()

func verify_text(tooltip_ui: Node) -> bool:
	var title: Label = tooltip_ui.find_child("TooltipTitle", true, false)
	if not completion.require(title != null and title.text == "Tank", "expected Tank title"):
		return false
	if not completion.require(title.get_theme_color("font_color").is_equal_approx(Color.WHITE), "title must remain white"):
		return false
	var description := PackedStringArray()
	var reasons := PackedStringArray()
	var index := 0
	while true:
		var line: Label = tooltip_ui.find_child("TooltipLine%dLeft" % index, true, false)
		if line == null:
			break
		if line.get_theme_color("font_color").is_equal_approx(Color.RED):
			reasons.append(line.text)
		else:
			if not completion.require(reasons.is_empty(), "the reason must follow the description"):
				return false
			description.append(line.text)
		index += 1
	return completion.require(" ".join(description) == DESCRIPTION, "wrapped Tank description") \
		and completion.require(" ".join(reasons) == REASON, "red queue-pending reason")
