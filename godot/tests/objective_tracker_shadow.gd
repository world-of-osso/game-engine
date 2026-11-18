extends SceneTree
# The Stockade preview and the scenario tracker use the same objective row and native canvas.

func _initialize() -> void:
	call_deferred("run_test")

func run_test() -> void:
	var result = preload("res://tests/completion.gd").new(self, 1)
	RenderingServer.set_default_clear_color(Color(0.26, 0.30, 0.34))
	var ui := ClassDB.instantiate("RegistryUi") as Node
	root.add_child(ui)
	var error: String = ui.show_forever_dungeon_tracker_preview()
	if not result.require(error.is_empty(), error):
		return
	var label := ui.find_child("DungeonBoss1Text", true, false) as Label
	var nub := ui.find_child("DungeonBoss1Nub", true, false) as Control
	var check := ui.find_child("DungeonBoss0Check", true, false) as Control
	if not result.require(label != null and label.text == "Lord Overheat" and label.is_visible_in_tree(), "incomplete caption"):
		return
	if not result.require(nub != null and check != null and nub.is_visible_in_tree() and check.is_visible_in_tree(), "incomplete nub and completed check"):
		return
	var region := Rect2i(label.get_global_rect()).grow(2)
	var original := await pixels(region)
	label.add_theme_constant_override("shadow_outline_size", 0)
	var retail_shadow := await pixels(region)
	if not result.require(original == retail_shadow, "an expanded shadow darkens the objective caption"):
		return
	label.add_theme_color_override("font_shadow_color", Color.TRANSPARENT)
	var without_shadow := await pixels(region)
	if not result.require(retail_shadow != without_shadow, "caption must keep its authored offset shadow"):
		return
	var offset := Vector2i(label.get_theme_constant("shadow_offset_x"), label.get_theme_constant("shadow_offset_y"))
	if not result.require(offset == Vector2i(1, 1), "Retail shadow is one pixel right and down"):
		return
	result.case_done()
	result.finish(true)

func pixels(region: Rect2i) -> PackedByteArray:
	await process_frame
	await RenderingServer.frame_post_draw
	return root.get_texture().get_image().get_region(region).get_data()
