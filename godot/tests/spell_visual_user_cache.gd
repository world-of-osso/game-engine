extends SceneTree

## Run with extracted-only, read-only data and a fresh Godot user directory.
## The retired override must not redirect derived catalog writes into the bundle.

func _initialize() -> void:
	call_deferred("run")

func run() -> void:
	if WowAssetLoader.new().asset_runtime_status().mode != "ExtractedOnly":
		_fail("spell cache fixture requires extracted-only")
		return
	var bundle_cache := ProjectSettings.globalize_path("res://../data/cache")
	var user_cache := ProjectSettings.globalize_path("user://cache")
	if not _visual_cache_names(user_cache).is_empty():
		_fail("spell cache fixture requires a cold user cache")
		return
	var shipped_before := _visual_cache_names(bundle_cache)
	OS.set_environment("GAME_ENGINE_SPELL_VISUAL_CACHE_DIR", bundle_cache)
	var client: Node = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var deadline := Time.get_ticks_msec() + 60000
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var names := _visual_cache_names(user_cache)
		if names.is_empty():
			continue
		var path := user_cache.path_join(names[0])
		var file := FileAccess.open(path, FileAccess.READ)
		if file == null or file.get_length() == 0:
			_fail("new user spell cache is unreadable: " + path)
			return
		if _visual_cache_names(bundle_cache) != shipped_before:
			_fail("spell cache file set changed inside shipped data")
			return
		print("SPELL_USER_CACHE_PASS ", JSON.stringify({"path": path, "bytes": file.get_length()}))
		file.close()
		quit(0)
		return
	_fail("spell-visual cache was not created in the writable user directory")

func _visual_cache_names(directory: String) -> PackedStringArray:
	var names := PackedStringArray()
	if DirAccess.dir_exists_absolute(directory):
		for name in DirAccess.get_files_at(directory):
			if name.begins_with("spell_visuals-") and name.ends_with(".bin"):
				names.append(name)
	return names

func _fail(message: String) -> void:
	push_error(message)
	quit(1)
