extends SceneTree

const CAPTURE_SIZE := Vector2i(1920, 1080)
const RIGHT_PANE_OFFSET := Vector2i(398, 20)
const RIGHT_PANE_SIZE := Vector2i(233, 464)
const INSET_BOTTOM_OVERHANG := 1 # NineSliceLayouts.lua positions its 3px edge at y+height-2.
const MIN_VISIBLE_EDGE_PIXELS := 48

func _initialize() -> void:
	call_deferred("capture")

func capture() -> void:
	var output := OS.get_environment("CHARACTER_FRAME_BORDER_CAPTURE")
	if output.is_empty():
		fail("CHARACTER_FRAME_BORDER_CAPTURE is required")
		return
	root.size = CAPTURE_SIZE
	var ui := ClassDB.instantiate("RegistryUi") as Node
	root.add_child(ui)
	await process_frame
	var error: String = ui.call("show_buttonfit_service_preview", "character", true)
	if not error.is_empty():
		ui.free()
		fail(error)
		return
	for frame in range(240):
		await process_frame
		await RenderingServer.frame_post_draw
	var frame_control := ui.find_child("CharacterFrame", true, false) as Control
	var stats_background := ui.find_child("CharacterFrameInsetRightBg", true, false) as Control
	var right_edge := ui.find_child("CharacterFrameInsetRightBorderRightEdge", true, false) as Control
	var bottom_edge := ui.find_child("CharacterFrameInsetRightBorderBottomEdge", true, false) as Control
	var with_border := root.get_texture().get_image()
	if with_border == null or with_border.get_size() != CAPTURE_SIZE:
		ui.free()
		fail("CharacterFrame capture must be 1920x1080")
		return
	var frame_visible := frame_control != null and frame_control.is_visible_in_tree()
	var stats_visible := stats_background != null and stats_background.is_visible_in_tree()
	var right_edge_visible := right_edge != null and right_edge.is_visible_in_tree()
	var bottom_edge_visible := bottom_edge != null and bottom_edge.is_visible_in_tree()
	if not frame_visible or not stats_visible or not right_edge_visible or not bottom_edge_visible:
		ui.free()
		fail("Forever CharacterFrame, stats pane, or inset border is not visible")
		return
	var pane_position := Vector2i(frame_control.get_global_rect().position) + RIGHT_PANE_OFFSET
	var pane := Rect2i(pane_position, RIGHT_PANE_SIZE)
	var right_rect := control_rect(right_edge)
	var bottom_rect := control_rect(bottom_edge)
	var source_edge_bounds := Rect2i(
		pane.position,
		pane.size + Vector2i(0, INSET_BOTTOM_OVERHANG)
	)
	if not pane.encloses(right_rect) or not source_edge_bounds.encloses(bottom_rect):
		ui.free()
		fail("InsetFrameTemplate edges are outside the source pane bounds")
		return

	right_edge.hide()
	await wait_for_render()
	var without_right := root.get_texture().get_image()
	right_edge.show()
	bottom_edge.hide()
	await wait_for_render()
	var without_bottom := root.get_texture().get_image()
	bottom_edge.show()
	await wait_for_render()

	var right_pixels := changed_pixels(with_border, without_right, right_rect)
	var bottom_pixels := changed_pixels(with_border, without_bottom, bottom_rect)
	if right_pixels < MIN_VISIBLE_EDGE_PIXELS or bottom_pixels < MIN_VISIBLE_EDGE_PIXELS:
		ui.free()
		var edge_error := "InsetFrameTemplate art is occluded: "
		edge_error += "visible right=%d bottom=%d pixels; each needs %d" % [right_pixels, bottom_pixels, MIN_VISIBLE_EDGE_PIXELS]
		fail(edge_error)
		return
	if with_border.save_png(output) != OK:
		ui.free()
		fail("Could not save CharacterFrame capture: " + output)
		return
	var pass_message := (
		"PASS: Forever CharacterFrame inset pixels; right=%d bottom=%d; capture=%s"
		% [right_pixels, bottom_pixels, output]
	)
	print(pass_message)
	ui.free()
	quit(0)

func wait_for_render() -> void:
	await process_frame
	await RenderingServer.frame_post_draw

func control_rect(control: Control) -> Rect2i:
	var rect := control.get_global_rect()
	return Rect2i(Vector2i(rect.position), Vector2i(rect.size))

func changed_pixels(before: Image, after: Image, rect: Rect2i) -> int:
	var changed := 0
	for y in range(rect.position.y, rect.end.y):
		for x in range(rect.position.x, rect.end.x):
			var left := before.get_pixel(x, y)
			var right := after.get_pixel(x, y)
			var delta := maxf(
				absf(left.r - right.r),
				maxf(absf(left.g - right.g), absf(left.b - right.b))
			)
			if delta > 0.005:
				changed += 1
	return changed

func fail(message: String) -> void:
	push_error(message)
	quit(1)
