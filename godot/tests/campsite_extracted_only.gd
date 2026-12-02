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
		if fixture.preview_ready():
			return check_razorwind_sky(fixture) if id == 145 else ""
		await process_frame
	return "Timed out waiting for the complete preview"

# The authored 120-batch Razorwind Shores sky must retain distinct ordered draw
# priorities below the fog cone and transparent scene geometry.
func check_razorwind_sky(fixture: Node) -> String:
	var sky := fixture.find_child("AuthoredSky7409758", true, false)
	if sky == null:
		return "Missing authored Razorwind Shores sky"
	var priorities: Array[int] = []
	for child in sky.get_children():
		if child is MeshInstance3D:
			priorities.append(child.get_surface_override_material(0).render_priority)
	if priorities.size() != 120:
		return "Expected 120 sky batches, got %d" % priorities.size()
	for i in range(priorities.size()):
		if priorities[i] >= -1 or (i > 0 and priorities[i] <= priorities[i - 1]):
			return "Wrong sky batch draw priorities: %s" % [priorities]
	return ""

func run() -> void:
	root.size = Vector2i(1280, 720)
	var loader := WowAssetLoader.new()
	if loader.asset_runtime_status().mode != "ExtractedOnly":
		push_error("Require GAME_ENGINE_ASSET_MODE=extracted-only")
		quit(1)
		return
	var fixture: Node = ClassDB.instantiate("CampsitePreviewFixture")
	root.add_child(fixture)
	var scenes: Dictionary = fixture.read_offered_scenes()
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
