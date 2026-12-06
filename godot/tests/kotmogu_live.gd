extends SceneTree

## Private Forever map-998 observation. Gameplay actions use normal native IPC/UDP.
var client: Node
var directory := OS.get_environment("BG_DIRECTORY")
var next_sample := 0
var captured := ""
var started := 0

func _initialize() -> void:
	Engine.max_fps = 60
	call_deferred("run_probe")

func run_probe() -> void:
	var server := OS.get_environment("GODOT_TEST_SERVER")
	if server != "127.0.0.1:5712" or directory.is_empty():
		fail("Private Kotmogu endpoint and directory required")
		return
	root.size = Vector2i(1280, 720)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	started = Time.get_ticks_msec()
	var ready_map := -1
	while Time.get_ticks_msec() - started < 1_700_000:
		await process_frame
		var state: Dictionary = client.account_state()
		if Time.get_ticks_msec() >= next_sample:
			next_sample = Time.get_ticks_msec() + 1000
			sample(state)
			if settled(state) and state.world_map_id != ready_map:
				ready_map = state.world_map_id
				print("FIXTURE SETTLED ", ready_map)
		var request := directory.path_join("capture-request.txt")
		if FileAccess.file_exists(request):
			var path := FileAccess.get_file_as_string(request).strip_edges()
			if path != captured and path.begins_with("/syncthing/AgentShared/2026-12-06/kotmogu/"):
				await RenderingServer.frame_post_draw
				if root.get_texture().get_image().save_png(path) != OK:
					fail("Could not save " + path)
					return
				captured = path
				print("FIXTURE CAPTURED ", path)
		if FileAccess.file_exists(directory.path_join("done")):
			client.free()
			quit(0)
			return
	fail("Kotmogu proof deadline")

func settled(state: Dictionary) -> bool:
	return state.screen == "InWorld" and state.ui_skin == "Forever" and state.local_player_position != null and state.terrain.pending_count == 0 and not state.terrain.parsed_tiles.is_empty() and state.world_objects.pending == 0 and state.world_objects.spawned > 0

func sample(state: Dictionary) -> void:
	var value := {"elapsed_ms": Time.get_ticks_msec() - started, "map_id":state.world_map_id, "screen":state.screen, "skin":state.ui_skin, "position":str(state.local_server_position), "visual_position":str(state.local_player_position), "ground_waiting":state.teleport_ground_waiting, "pvp_json":state.pvp_snapshot_json, "settled":settled(state)}
	print("MEMORY_SAMPLE ", JSON.stringify(value))

func fail(message: String) -> void:
	push_error(message)
	print("FIXTURE FAIL ", message)
	quit(1)
