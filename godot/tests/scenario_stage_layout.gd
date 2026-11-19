extends SceneTree
# Run with a rendering display. Optional GODOT_STAGE_CAPTURE_PREFIX saves both 3x crops.

const CASES := ["Take Back Goldshire", "Static on the Line: Take Back Goldshire"]
const BANNER_WIDTH := 253.0 # evergreen-scenario-trackerheader, 1x
const RECT_EPSILON := 1.0 # native layout rounds to whole pixels

func _initialize() -> void:
	call_deferred("run_test")

func run_test() -> void:
	var result = preload("res://tests/completion.gd").new(self, CASES.size())
	RenderingServer.set_default_clear_color(Color(0.26, 0.30, 0.34))
	var failures: Array[String] = []
	for index in range(CASES.size()):
		var ui := ClassDB.instantiate("RegistryUi") as Node
		root.add_child(ui)
		var error: String = ui.show_forever_scenario_tracker_preview(CASES[index])
		if not result.require(error.is_empty(), error):
			return
		var banner := ui.find_child("ScenarioObjectiveTrackerStageBlockNormalBG", true, false) as Control
		var stage := ui.find_child("ScenarioObjectiveTrackerStage", true, false) as Label
		var title := ui.find_child("ScenarioObjectiveTrackerStageName", true, false) as Label
		if not result.require(banner != null and stage != null and title != null, "scenario stage nodes are missing"):
			return
		# Textures decode asynchronously; sample after the canvas has drawn.
		for frame in range(20):
			await process_frame
			await RenderingServer.frame_post_draw
		var lines := index + 1
		if not result.require(save_crop(banner.get_global_rect(), lines), "could not write the rendered crop"):
			return
		if stage.text == "Stage 1" and title.text == CASES[index] and matches_retail(banner, stage, title, lines):
			result.case_done()
		else:
			failures.append("%d-line stage does not match the Retail layout" % lines)
		ui.queue_free()
		await process_frame
	if result.require(failures.is_empty(), "; ".join(failures)):
		result.finish(true)

func matches_retail(banner: Control, stage: Label, title: Label, lines: int) -> bool:
	var art := banner.get_global_rect()
	var stage_rect := stage.get_global_rect()
	var name_rect := title.get_global_rect()
	var scale := art.size.x / BANNER_WIDTH
	var stage_top := 18.0 if lines == 1 else 10.0
	var expected_stage := Rect2(Vector2(15.0, stage_top), Vector2(210.0, 18.0))
	var expected_name := Rect2(Vector2(15.0, stage_top + 18.0 + 4.0), Vector2(172.0, 28.0))
	print("Stage layout ", lines, " line(s): art=", art, " stage=", stage_rect, " name=", name_rect,
		" align=", stage.vertical_alignment, "/", title.vertical_alignment,
		" visible lines=", stage.get_visible_line_count(), "/", title.get_visible_line_count())
	return (banner.is_visible_in_tree() and stage.is_visible_in_tree() and title.is_visible_in_tree()
		and art.encloses(stage_rect) and art.encloses(name_rect)
		and rect_matches(stage_rect, expected_stage, art.position, scale)
		and rect_matches(name_rect, expected_name, art.position, scale)
		and stage.vertical_alignment == VERTICAL_ALIGNMENT_CENTER and title.vertical_alignment == VERTICAL_ALIGNMENT_TOP
		and stage.get_visible_line_count() == 1 and title.get_visible_line_count() == lines)

func rect_matches(rect: Rect2, authored: Rect2, art_origin: Vector2, scale: float) -> bool:
	var expected := Rect2(art_origin + authored.position * scale, authored.size * scale)
	return rect.grow(RECT_EPSILON).encloses(expected) and expected.grow(RECT_EPSILON).encloses(rect)

func save_crop(art: Rect2, lines: int) -> bool:
	var prefix := OS.get_environment("GODOT_STAGE_CAPTURE_PREFIX")
	if prefix.is_empty():
		return true
	var image := root.get_texture().get_image()
	if image == null or image.is_empty():
		return false
	# Include the scenario module header above the banner.
	var padding := 4
	var header := 28
	var region := Rect2i(art).grow(padding)
	region.position.y -= header
	region.size.y += header
	var crop := image.get_region(region.intersection(Rect2i(Vector2i.ZERO, image.get_size())))
	crop.resize(crop.get_width() * 3, crop.get_height() * 3, Image.INTERPOLATE_NEAREST)
	return crop.save_png("%s-%d-line-3x.png" % [prefix, lines]) == OK
