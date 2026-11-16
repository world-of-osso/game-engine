extends SceneTree

# Inject the actual creature-display state, then warm its world template and reopen.
# No server, account, trust or mission flow is required.
var fixture: Node3D
var output := OS.get_environment("GODOT_CAPTURE_DIR")

func _initialize() -> void:
	Engine.max_fps = 60
	call_deferred("run_test")

func run_test() -> void:
	root.size = Vector2i(1280, 720)
	fixture = ClassDB.instantiate("SurvivalNpcPortraitFixture")
	root.add_child(fixture)
	check_error(fixture.initialize())
	await wait_for_portrait()
	var before: Dictionary = fixture.portrait_state()
	check_creature_path(before)
	var cold_image: Image = before.image
	save_image(cold_image, "portrait-cold.png")

	fixture.spawn_world_unit()
	var deadline := Time.get_ticks_msec() + 60000
	while not fixture.world_model_ready() and Time.get_ticks_msec() < deadline:
		check_error(fixture.tick())
		await process_frame
	check(fixture.world_model_ready(), "world model/template must finish building")
	check_error(fixture.reopen_recruited())
	await wait_for_portrait()
	var after: Dictionary = fixture.portrait_state()
	check_creature_path(after)
	var warm_image: Image = after.image
	save_image(warm_image, "portrait-after-world-template.png")
	var difference := image_difference(cold_image, warm_image)
	print("TRANSIENT_PORTRAIT_BOUNDARY before=%s after=%s pixel_difference=%.6f" % [
		before.appearance, after.appearance, difference,
	])
	check(cold_image.get_width() == warm_image.get_width(), "same portrait width")
	check(cold_image.get_height() == warm_image.get_height(), "same portrait height")
	check(difference < 0.01, "world template must not remove Transient's portrait textures")
	await RenderingServer.frame_post_draw
	save_image(root.get_texture().get_image(), "recruited-portrait-fixture.png")
	fixture.free()
	await process_frame
	print("PASS survival_npc_portrait_retains_textures_after_world_template")
	quit(0)

func wait_for_portrait() -> void:
	var deadline := Time.get_ticks_msec() + 60000
	while Time.get_ticks_msec() < deadline:
		check_error(fixture.tick())
		await process_frame
		var state: Dictionary = fixture.portrait_state()
		if state.get("model_shown", false) and state.get("mask_loaded", false) and not state.get("pending", true):
			for _frame in range(4):
				await process_frame
				await RenderingServer.frame_post_draw
			return
	check(false, "portrait did not finish loading")

func check_creature_path(state: Dictionary) -> void:
	check(not state.character_visual and not state.player, "Transient has no character-customization/player fields")
	check(state.appearance == "creature display 32816 items 0", "Transient stays on the creature display path")
	check(state.image != null and not state.image.is_empty(), "portrait has rendered pixels")

func image_difference(first: Image, second: Image) -> float:
	check(first.get_size() == second.get_size(), "portrait dimensions agree")
	var total := 0.0
	for y in range(first.get_height()):
		for x in range(first.get_width()):
			var a := first.get_pixel(x, y)
			var b := second.get_pixel(x, y)
			total += absf(a.r - b.r) + absf(a.g - b.g) + absf(a.b - b.b) + absf(a.a - b.a)
	return total / float(4 * first.get_width() * first.get_height())

func save_image(image: Image, filename: String) -> void:
	if output.is_empty():
		return
	check(DirAccess.make_dir_recursive_absolute(output) == OK, "create capture directory")
	check(image.save_png(output.path_join(filename)) == OK, "save " + filename)

func check_error(error: String) -> void:
	check(error.is_empty(), error)

func check(condition: bool, message: String) -> void:
	if not condition:
		push_error("FAIL: " + message)
		quit(1)
		assert(condition, message)
