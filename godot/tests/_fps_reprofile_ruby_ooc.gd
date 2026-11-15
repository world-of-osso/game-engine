extends "res://tests/_fps_reprofile_frame_benchmark.gd"

const RUBY_STAGE := Vector3(1450.0, 330.0, 295.0)

func run_test() -> void:
	root.size = parse_resolution(OS.get_environment("BENCH_RESOLUTION"))
	var server := OS.get_environment("GODOT_TEST_SERVER")
	var account := OS.get_environment("BENCH_ACCOUNT")
	var character := OS.get_environment("BENCH_CHARACTER")
	if server == "" or account == "" or character == "":
		fail("GODOT_TEST_SERVER, BENCH_ACCOUNT and BENCH_CHARACTER are required")
		return
	RenderingServer.viewport_set_measure_render_time(root.get_viewport_rid(), true)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var error = client.connect_account(server, account, PASSWORD, false)
	if error != "":
		fail("Fixture connection: " + error)
		return
	if not await enter_world(character):
		return
	player = client.get_node_or_null("WorldUnits/" + character) as Node3D
	if player == null:
		fail("No local player node WorldUnits/" + character)
		return
	signal_driver("online")
	if not await wait_for_staged_marker():
		fail("Ruby follower party was not staged by the server harness")
		return
	if not await wait_until(func(): return world_position().distance_to(RUBY_STAGE) < 8.0, 120.0):
		fail("Ruby party player was not moved to the standard stage: " + str(world_position()))
		return
	player = client.get_node_or_null("WorldUnits/" + character) as Node3D
	client.set_world_minutes(WORLD_MINUTES)
	client.set_camera_orbit(0.0, PITCH, DISTANCE)
	await create_timer(8.0).timeout
	var state: Dictionary = client.account_state()
	var units := client.get_node_or_null("WorldUnits")
	print("RUBY_PARTY_SCENE position=", world_position(), " units=", units.get_child_count() if units != null else -1,
		" world_particles=", state.world_objects.get("particles", {}),
		" unit_particles=", state.get("unit_particles", {}),
		" game_object_particles=", state.get("game_object_particles", {}),
		" pending=", state.world_objects.pending)
	if not await wait_for_measure_gate():
		print("BENCH_GATE_ABORT")
		client.free()
		quit(0)
		return
	var seconds := float(OS.get_environment("RUBY_SEGMENT_S")) if OS.get_environment("RUBY_SEGMENT_S") != "" else 35.0
	await measure("ruby_party", seconds, func(_t: float): pass, true)
	state = client.account_state()
	print("RUBY_PARTY_AFTER world_particles=", state.world_objects.get("particles", {}),
		" unit_particles=", state.get("unit_particles", {}),
		" game_object_particles=", state.get("game_object_particles", {}))
	print("FIXTURE RUBY_OOC_DONE")
	client.free()
	quit(0)

func wait_for_staged_marker() -> bool:
	var path := OS.get_environment("DIAG_MARKER")
	if path == "":
		return false
	var deadline := Time.get_ticks_msec() + 60000
	while Time.get_ticks_msec() < deadline:
		var marker := FileAccess.open(path, FileAccess.READ)
		if marker != null:
			var value := marker.get_as_text().strip_edges()
			marker.close()
			if value == "staged":
				return true
		await process_frame
	return false

func wait_for_measure_gate() -> bool:
	var path := OS.get_environment("BENCH_GATE")
	if path == "":
		return true
	var ready := FileAccess.open(path, FileAccess.WRITE)
	if ready == null:
		fail("Could not write benchmark gate: " + path)
		return false
	ready.store_line("ready")
	ready.close()
	var deadline := Time.get_ticks_msec() + 120000
	while Time.get_ticks_msec() < deadline:
		var current := FileAccess.open(path, FileAccess.READ)
		if current != null:
			var value := current.get_as_text().strip_edges()
			current.close()
			if value == "measure":
				return true
			if value == "abort":
				return false
		await process_frame
	return false

func signal_driver(stage: String) -> void:
	var file := FileAccess.open(OS.get_environment("DIAG_MARKER"), FileAccess.WRITE)
	if file == null:
		fail("Could not write the server staging marker")
		return
	file.store_line(stage)
	file.close()

func world_position() -> Vector3:
	var position = client.account_state().local_player_position
	return position if position != null else Vector3.INF

func wait_until(condition: Callable, seconds: float) -> bool:
	var deadline := Time.get_ticks_msec() + int(seconds * 1000.0)
	while Time.get_ticks_msec() < deadline:
		if condition.call():
			return true
		await create_timer(0.25).timeout
	return false
