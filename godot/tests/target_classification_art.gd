extends SceneTree

const FRAME_SIZE := Vector2i(1920, 1080)
const DRAGON_OFFSET := Vector2(141, 8)
const DRAGON_SIZE := Vector2(80, 79)

var output_dir := ""
var phase := ""
var expect_forever_dragon := false
var report: FileAccess

func _initialize() -> void:
	call_deferred("capture_target_frames")

func capture_target_frames() -> void:
	root.content_scale_size = Vector2i.ZERO
	root.size = FRAME_SIZE
	output_dir = OS.get_environment("TARGET_CLASSIFICATION_CAPTURE_DIR")
	phase = OS.get_environment("TARGET_CLASSIFICATION_PHASE")
	expect_forever_dragon = OS.get_environment("TARGET_CLASSIFICATION_EXPECT_FOREVER_DRAGON") == "1"
	if output_dir.is_empty() or phase.is_empty():
		fail("Set TARGET_CLASSIFICATION_CAPTURE_DIR and TARGET_CLASSIFICATION_PHASE")
		return
	DirAccess.make_dir_recursive_absolute(output_dir.path_join(phase))
	report = FileAccess.open(output_dir.path_join(phase + "-pixel-report.txt"), FileAccess.WRITE)
	if report == null:
		fail("Could not create pixel report")
		return

	for state in [
		{"skin": "forever", "forever": true, "dead": false},
		{"skin": "forever", "forever": true, "dead": true},
		{"skin": "modern", "forever": false, "dead": false},
		{"skin": "modern", "forever": false, "dead": true},
	]:
		if not await capture_target_state(state):
			return
	quit(0)

func capture_target_state(state: Dictionary) -> bool:
	var ui = ClassDB.instantiate("RegistryUi")
	root.add_child(ui)
	var error: String = ui.show_target_classification_preview(state.forever, state.dead)
	if not error.is_empty():
		return fail("Could not build %s target preview: %s" % [state.skin, error])
	for _frame in range(90):
		await process_frame
		await RenderingServer.frame_post_draw

	var target := ui.find_child("TargetFrame", true, false) as Control
	if target == null or not target.is_visible_in_tree():
		return fail("%s target frame is missing" % state.skin)
	var expected_frame_size := Vector2(240, 60) if state.forever else Vector2(232, 100)
	if target.size != expected_frame_size:
		return fail("%s target frame size is %s, expected %s" % [state.skin, target.size, expected_frame_size])
	var dragon := ui.find_child("TargetBossPortraitFrameTexture", true, false) as Control
	if state.forever:
		if expect_forever_dragon != (dragon != null and dragon.is_visible_in_tree()):
			return fail("Forever dragon presence did not match the requested capture phase")
	else:
		if dragon == null or not dragon.is_visible_in_tree():
			return fail("Modern elite dragon is missing")
		var anchor := dragon.global_position - target.global_position
		if not anchor.is_equal_approx(DRAGON_OFFSET) or not dragon.size.is_equal_approx(DRAGON_SIZE):
			return fail("Modern dragon anchor/size changed: position=%s size=%s" % [anchor, dragon.size])

	var name := ui.find_child("TargetName", true, false) as Label
	var level := ui.find_child("TargetLevelText", true, false) as Label
	var health_text := ui.find_child("TargetHealthBarText", true, false) as Label
	if name == null or name.text != "Deepstone Earthshaper" or level == null:
		return fail("Target text is missing: name=%s level=%s" % [name, level])
	if state.forever and level.text != "10+":
		return fail("Forever elite suffix changed: %s" % level.text)
	if state.dead and state.forever and (health_text == null or health_text.text != "Dead"):
		return fail("Forever dead label is missing: %s" % health_text)

	var image := root.get_texture().get_image()
	if image == null or image.get_size() != FRAME_SIZE:
		return fail("Capture framebuffer is not 1920x1080")
	var label_region := text_region(ui)
	var defects := 0
	var clean_image := image
	if dragon != null and dragon.is_visible_in_tree():
		dragon.hide()
		for _frame in range(3):
			await process_frame
			await RenderingServer.frame_post_draw
		clean_image = root.get_texture().get_image()
		defects = changed_pixels(image, clean_image, label_region)

	var state_name := "dead" if state.dead else "alive"
	var stem := "%s-%s-elite-%s" % [phase, state.skin, state_name]
	var full_path := output_dir.path_join(phase).path_join(stem + ".png")
	var clean_path := output_dir.path_join(phase).path_join(stem + "-no-dragon.png")
	var crop_path := output_dir.path_join(phase).path_join(stem + "-3x.png")
	if image.save_png(full_path) != OK or clean_image.save_png(clean_path) != OK:
		return fail("Could not save target screenshots for " + stem)
	var frame_rect := target.get_global_rect()
	var crop_rect := Rect2i(
		Vector2i(roundi(frame_rect.position.x) - 12, roundi(frame_rect.position.y) - 12),
		Vector2i(roundi(frame_rect.size.x) + 24, roundi(frame_rect.size.y) + 48)
	)
	crop_rect = crop_rect.intersection(Rect2i(Vector2i.ZERO, image.get_size()))
	var crop := image.get_region(crop_rect)
	crop.resize(crop.get_width() * 3, crop.get_height() * 3, Image.INTERPOLATE_NEAREST)
	if crop.save_png(crop_path) != OK:
		return fail("Could not save 3x nearest-neighbour crop for " + stem)

	var dragon_rect := "none" if dragon == null else str(dragon.get_global_rect())
	var line := "%s skin=%s dead=%s frame=%s dragon=%s retail_dragon_pixels_over_text=%d full=%s crop=%s" % [
		phase, state.skin, state.dead, frame_rect, dragon_rect, defects, full_path, crop_path,
	]
	print(line)
	report.store_line(line)
	ui.queue_free()
	await process_frame
	return true

func text_region(ui: Node) -> Rect2i:
	var controls := []
	for name in ["TargetHealthBarText", "TargetName", "TargetLevelText"]:
		var control := ui.find_child(name, true, false) as Control
		if control != null and control.is_visible_in_tree():
			controls.append(control.get_global_rect())
	if controls.is_empty():
		return Rect2i()
	var left := controls[0].position.x
	var top := controls[0].position.y
	var right := controls[0].end.x
	var bottom := controls[0].end.y
	for rect in controls.slice(1):
		left = minf(left, rect.position.x)
		top = minf(top, rect.position.y)
		right = maxf(right, rect.end.x)
		bottom = maxf(bottom, rect.end.y)
	return Rect2i(roundi(left), roundi(top), ceili(right - left), ceili(bottom - top))

func changed_pixels(first: Image, second: Image, region: Rect2i) -> int:
	var bounds := region.intersection(Rect2i(Vector2i.ZERO, first.get_size()))
	var changed := 0
	for y in range(bounds.position.y, bounds.end.y):
		for x in range(bounds.position.x, bounds.end.x):
			if first.get_pixel(x, y) != second.get_pixel(x, y):
				changed += 1
	return changed

func fail(message: String) -> bool:
	push_error(message)
	quit(1)
	return false
