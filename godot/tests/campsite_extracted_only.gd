extends SceneTree

# All offered campsites, using the production native preview and no character or server.
# Run with GAME_ENGINE_ASSET_MODE=extracted-only and a fresh Godot user directory.
const LOAD_TIMEOUT_MS := 90000

func _initialize() -> void:
	call_deferred("run")

func load_scene(fixture: Node, id: int) -> String:
	fixture.select_scene(id)
	var deadline := Time.get_ticks_msec() + LOAD_TIMEOUT_MS
	while Time.get_ticks_msec() < deadline:
		var error: String = fixture.tick()
		if not error.is_empty():
			return error
		if fixture.call("ready"):
			return ""
		await process_frame
	return "Timed out waiting for the complete preview"

func run() -> void:
	root.size = Vector2i(1280, 720)
	var loader := WowAssetLoader.new()
	if loader.asset_runtime_status().mode != "ExtractedOnly":
		push_error("Require GAME_ENGINE_ASSET_MODE=extracted-only")
		quit(1)
		return
	var fixture: Node = ClassDB.instantiate("CampsitePreviewFixture")
	root.add_child(fixture)
	var scenes: Dictionary = fixture.offered_scenes()
	if scenes.has("error") or scenes.size() < 2:
		push_error("Missing offered campsite catalog: %s" % scenes)
		quit(1)
		return
	var completed := 0
	for id in scenes:
		print("CAMPSITE_BEGIN %d %s" % [id, scenes[id]])
		var error := await load_scene(fixture, id)
		if error.is_empty():
			print("CAMPSITE_PASS %d %s" % [id, scenes[id]])
			completed += 1
		else:
			push_error("CAMPSITE_FAIL %d %s: %s" % [id, scenes[id], error])
	var status := loader.asset_runtime_status()
	print("CAMPSITE_RUNTIME ", status)
	fixture.queue_free()
	await process_frame
	if completed != scenes.size() or status.forbidden_casc_accesses != 0:
		quit(1)
		return
	print("ALL_CASES_DONE %d/%d" % [completed, scenes.size()])
	quit(0)
