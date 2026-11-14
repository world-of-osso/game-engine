extends "res://tests/frame_benchmark.gd"

func run_test() -> void:
	root.size = parse_resolution(OS.get_environment("BENCH_RESOLUTION"))
	var server := OS.get_environment("GODOT_TEST_SERVER")
	var account := OS.get_environment("BENCH_ACCOUNT")
	var character := OS.get_environment("BENCH_CHARACTER")
	var output := OS.get_environment("MINIMAP_INFO_BAR_SCREENSHOT")
	if server.is_empty() or account.is_empty() or character.is_empty() or output.is_empty():
		fail("Server, account, character and screenshot path are required")
		return

	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var error: String = client.connect_account(server, account, PASSWORD, false)
	if not error.is_empty():
		fail("Fixture connection: " + error)
		return
	if not await enter_world(character):
		return
	if not await select_forever_skin():
		return

	client.set_camera_orbit(0.0, PITCH, DISTANCE)
	await create_timer(5.0).timeout
	var state: Dictionary = client.account_state()
	if state.screen != "InWorld" or state.ui_skin != "Forever" or not Readiness.is_ready(state):
		fail("Capture state is not ready: " + str(state))
		return
	await RenderingServer.frame_post_draw
	var image := root.get_texture().get_image()
	if image == null or image.is_empty() or image.save_png(output) != OK:
		fail("Could not save Forever screenshot: " + output)
		return
	print("MINIMAP_INFO_BAR_CAPTURED ", image.get_width(), "x", image.get_height(),
		" fps=", Engine.get_frames_per_second(), " skin=", state.ui_skin, " screenshot=", output)
	client.free()
	quit(0)

func select_forever_skin() -> bool:
	var error: String = client.preview_world_skin(true)
	if not error.is_empty():
		fail("Could not select Forever skin: " + error)
		return false
	await process_frame
	return true
