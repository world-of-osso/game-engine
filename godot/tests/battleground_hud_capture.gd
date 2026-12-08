extends SceneTree

# Offline seeds: map ID, match template ID, recipient world states, visible art or text.
const CASES := [
	[2106, 1014, [[1545, 1], [1546, 2]], "WorldStateWidget1640leftIcon1Art"],
	[529, 1018, [[17325, 2], [17330, 1]], "WorldStateWidget1645leftIcon1Art"],
	[2107, 1018, [[17325, 2], [17330, 1]], "WorldStateWidget1645leftIcon1Art"],
	[761, 120, [[17359, 2], [17355, 1]], "WorldStateWidget1670leftIcon1Art"],
	[726, 108, [[1545, 2], [1546, 1]], "WorldStateWidget1640rightIcon1Art"],
	[566, 7, [[9808, 2], [9809, 1], [17367, 1], [17363, 1], [2718, 1], [2719, 70], [2720, 40]], "WorldStateWidget1672leftIcon3Art"],
	[2656, 1110, [[7852, 1], [1545, 2], [1546, 1], [25415, 1], [25420, 1], [25424, 1], [25423, 25], [25422, 0]], "WorldStateCaptureBar5384Spark"],
]

func _initialize() -> void:
	call_deferred("capture")

func capture() -> void:
	var output := OS.get_environment("BG_HUD_CAPTURES")
	if output.is_empty():
		fail("BG_HUD_CAPTURES is required")
		return
	for data in CASES:
		var ui = ClassDB.instantiate("RegistryUi")
		root.add_child(ui)
		var states: Array[Vector2i] = []
		for row in data[2]:
			states.append(Vector2i(row[0], row[1]))
		var error: String = ui.call("show_battleground_hud_preview", data[1], data[0], states)
		if not error.is_empty():
			fail(error)
			return
		for frame in range(3):
			await process_frame
			await RenderingServer.frame_post_draw
		if ui.find_child(data[3], true, false) == null:
			fail("Map %s has no %s" % [data[0], data[3]])
			return
		var path := output.path_join("forever-%s.png" % data[0])
		if root.get_texture().get_image().save_png(path) != OK:
			fail("Cannot write " + path)
			return
		print("CAPTURED ", path)
		ui.queue_free()
		await process_frame
	print("PASS: ", CASES.size(), " Forever battleground HUD captures")
	quit(0)

func fail(message: String) -> void:
	push_error(message)
	quit(1)
