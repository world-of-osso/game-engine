extends SceneTree

const CAPTURE_SIZE := Vector2i(1920, 1080)
const RIGHT_PANE_OFFSET := Vector2i(398, 20)
const RIGHT_PANE_SIZE := Vector2i(233, 464)
const BORDER_COLOR_DELTA := 0.08
const MIN_EDGE_COVERAGE := 0.6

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
	var image := root.get_texture().get_image()
	if image == null or image.get_size() != CAPTURE_SIZE:
		ui.free()
		fail("CharacterFrame capture must be 1920x1080")
		return
	var frame_visible := frame_control != null and frame_control.is_visible_in_tree()
	var stats_visible := stats_background != null and stats_background.is_visible_in_tree()
	if not frame_visible or not stats_visible:
		ui.free()
		fail("Forever CharacterFrame or its stats pane is not visible")
		return
	var pane_position := Vector2i(frame_control.get_global_rect().position) + RIGHT_PANE_OFFSET
	var pane := Rect2i(pane_position, RIGHT_PANE_SIZE)
	var right_coverage := edge_contrast_coverage(image, pane, true)
	var bottom_coverage := edge_contrast_coverage(image, pane, false)
	if right_coverage < MIN_EDGE_COVERAGE or bottom_coverage < MIN_EDGE_COVERAGE:
		ui.free()
		var coverage_error := "Retail stats inset border is not visible: right=%.2f bottom=%.2f" % [right_coverage, bottom_coverage]
		fail(coverage_error)
		return
	if image.save_png(output) != OK:
		ui.free()
		fail("Could not save CharacterFrame capture: " + output)
		return
	var pass_message := "PASS: Forever CharacterFrame InsetFrameTemplate pixels; right=%.2f bottom=%.2f; capture=%s" % [right_coverage, bottom_coverage, output]
	print(pass_message)
	ui.free()
	quit(0)

func edge_contrast_coverage(image: Image, pane: Rect2i, vertical: bool) -> float:
	var visible_samples := 0
	var sample_count := 0
	if vertical:
		for y in range(pane.position.y + 12, pane.end.y - 12, 4):
			var interior := average_vertical_strip(image, pane.end.x - 7, y, 3)
			if strip_contrasts(image, Rect2i(pane.end.x - 3, y - 1, 3, 3), interior):
				visible_samples += 1
			sample_count += 1
	else:
		for x in range(pane.position.x + 12, pane.end.x - 12, 4):
			var interior := average_horizontal_strip(image, x - 1, pane.end.y - 7, 3)
			if strip_contrasts(image, Rect2i(x - 1, pane.end.y - 2, 3, 3), interior):
				visible_samples += 1
			sample_count += 1
	return float(visible_samples) / maxf(1.0, float(sample_count))

func average_vertical_strip(image: Image, x: int, y: int, width: int) -> Color:
	var total := Color(0, 0, 0, 0)
	for offset in range(width):
		total += image.get_pixel(x + offset, y)
	return total / float(width)

func average_horizontal_strip(image: Image, x: int, y: int, height: int) -> Color:
	var total := Color(0, 0, 0, 0)
	for offset in range(height):
		total += image.get_pixel(x, y + offset)
	return total / float(height)

func strip_contrasts(image: Image, strip: Rect2i, interior: Color) -> bool:
	for y in range(strip.position.y, strip.end.y):
		for x in range(strip.position.x, strip.end.x):
			var color := image.get_pixel(x, y)
			if color_distance(color, interior) >= BORDER_COLOR_DELTA:
				return true
	return false

func color_distance(left: Color, right: Color) -> float:
	return maxf(absf(left.r - right.r), maxf(absf(left.g - right.g), absf(left.b - right.b)))

func fail(message: String) -> void:
	push_error(message)
	quit(1)
