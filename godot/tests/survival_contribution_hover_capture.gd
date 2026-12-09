extends SceneTree
## Render the production Forever collector and hit-test its Contribute button.
## No account, world, or server is required. Run on a private rendering display.

const BUTTON := "Contribution0Contribute"

func _initialize() -> void:
	call_deferred("capture")

func capture() -> void:
	var result = preload("res://tests/completion.gd").new(self, 2)
	var directory := OS.get_environment("GODOT_CONTRIBUTION_CAPTURE")
	if not result.require(not directory.is_empty() and DirAccess.dir_exists_absolute(directory), "GODOT_CONTRIBUTION_CAPTURE must be an existing directory"):
		return
	root.size = Vector2i(1920, 1080)
	RenderingServer.set_default_clear_color(Color(0.16, 0.18, 0.20))
	if not await capture_case(result, directory, 4, "stocked"):
		return
	if not await capture_case(result, directory, 0, "missing"):
		return
	result.finish(true)

func capture_case(result, directory: String, count: int, name: String) -> bool:
	var collector := ClassDB.instantiate("RegistryUi") as CanvasLayer
	var tooltip := ClassDB.instantiate("RegistryUi") as CanvasLayer
	if not result.require(collector != null and tooltip != null, "RegistryUi must be available"):
		return false
	root.add_child(collector)
	var error: String = collector.call("show_forever_contribution_preview", count)
	if not result.require(error.is_empty(), error):
		return false
	await process_frame
	root.add_child(tooltip)
	error = tooltip.call("show_frame_tooltip_preview", collector, BUTTON, Vector2(root.size))
	if not result.require(error.is_empty(), error):
		return false
	# Texture decoding and canvas draw finish asynchronously.
	for frame in range(24):
		await process_frame
		await RenderingServer.frame_post_draw
	var title := tooltip.find_child("TooltipTitle", true, false) as Label
	var expected := "You have %d/1 Simple Wood." % count
	if not result.require(title != null and title.is_visible_in_tree() and title.text == expected, "Tooltip must show: " + expected):
		return false
	var button := collector.find_child(BUTTON, true, false) as Button
	var frame := tooltip.find_child("TooltipFrame", true, false) as Control
	if not result.require(button != null and frame != null and button.disabled == (count == 0), "Tooltip owner state must match the carried supply"):
		return false
	var button_rect := button.get_global_rect()
	var frame_rect := frame.get_global_rect()
	var anchor_delta := absf(frame_rect.position.x - button_rect.end.x)
	if not result.require(anchor_delta <= 1.0, "Tooltip must align within one pixel of the button's right edge: button=%s tooltip=%s" % [button_rect, frame_rect]):
		return false
	var screenshot := root.get_texture().get_image()
	var path := directory.path_join("forever-" + name + ".png")
	if not result.require(screenshot.get_size() == Vector2i(1920, 1080) and screenshot.save_png(path) == OK, "Could not save " + path):
		return false
	print("CONTRIBUTION_HOVER ", expected, " ", path, " button=", button_rect, " tooltip=", frame_rect)
	tooltip.queue_free()
	collector.queue_free()
	await process_frame
	return result.case_done()
