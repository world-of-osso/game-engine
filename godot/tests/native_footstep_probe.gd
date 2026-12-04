extends RefCounted

var kit_gain := {}
var entry_gain := {}

func check(tree: SceneTree, client: Node, locomotion: RefCounted) -> String:
	var error := read_gains(ProjectSettings.globalize_path("res://../data/db2/active"))
	if error != "":
		return error
	var sound := client.get_node_or_null("NativeSound")
	var footsteps := sound.get_node_or_null("Footsteps") if sound != null else null
	if footsteps == null:
		return "NativeSound has no owned spatial Footsteps channel"
	for frame in range(12):
		await tree.process_frame
	if footsteps.get_child_count() != 0:
		return "Idle Stand emitted a footstep"
	error = await check_run(tree, locomotion, footsteps, 0.8, true)
	if error != "":
		return error
	var camera := client.get_node_or_null("WorldCamera") as Camera3D
	if camera == null or not camera.current:
		return "No current world camera for spatial audio listener"
	print("PASS: real GameClient Run contact/terrain/SoundKit/Ogg/effects gain; idle/stop quiet; camera current")
	return ""

func check_run(tree: SceneTree, locomotion: RefCounted, footsteps: Node, gain: float, should_play: bool) -> String:
	if footsteps.get_child_count() != 0:
		return "Previous step remained active before the next run"
	var input := InputEventKey.new()
	input.physical_keycode = KEY_W
	input.pressed = true
	tree.root.push_input(input, true)
	var observed_ids := {}
	var error := ""
	for frame in range(100):
		await tree.process_frame
		for child in footsteps.get_children():
			if child is AudioStreamPlayer and child.is_playing():
				if not should_play:
					error = "Muted Run emitted a footstep"
				elif locomotion.animation.current_animation_id() != 5:
					error = "Footstep played outside selected Run 5"
				elif not child.stream is AudioStreamOggVorbis:
					error = "Footstep did not decode an authored Ogg: " + str(child.stream)
				elif not step_has_expected_gain(child, gain):
					error = "Run footstep gain mismatch: kit=%s FDID=%s actual=%s scale=%s" % [child.get_meta("sound_kit_id", 0), child.stream.resource_name, child.volume_linear, gain]
				observed_ids[child.get_instance_id()] = true
		if error != "":
			break
	input.pressed = false
	tree.root.push_input(input, true)
	if error != "":
		return error
	for frame in range(80):
		await tree.process_frame
	if locomotion.animation.current_animation_id() != 0 or footsteps.get_child_count() != 0:
		return "Stopped movement retained footsteps or did not return to Stand"
	if should_play and observed_ids.size() < 2:
		return "Repeated Run contacts did not yield multiple independent emitters: " + str(observed_ids.size())
	return ""

func read_gains(directory: String) -> String:
	var catalogs: Array[FileAccess] = []
	for name in ["SoundKit.csv", "FootstepTerrainLookup.csv", "SoundKitEntry.csv"]:
		var path := directory.path_join(name)
		var catalog := FileAccess.open(path, FileAccess.READ)
		if catalog == null:
			return "Cannot open footstep catalog %s: %s" % [path, error_string(FileAccess.get_open_error())]
		catalogs.append(catalog)
	read_kit_gains(catalogs[0])
	read_entry_gains(catalogs[1], catalogs[2])
	return ""

func read_kit_gains(kits: FileAccess) -> void:
	var headers := kits.get_csv_line()
	var id_col := headers.find("ID")
	var gain_col := headers.find("VolumeFloat")
	while not kits.eof_reached():
		var row := kits.get_csv_line()
		if row.size() > gain_col:
			kit_gain[int(row[id_col])] = float(row[gain_col])

func read_entry_gains(lookup: FileAccess, entries: FileAccess) -> void:
	var headers := lookup.get_csv_line()
	var dry_col := headers.find("SoundID")
	var wet_col := headers.find("SoundIDSplash")
	var footstep_kits := {}
	while not lookup.eof_reached():
		var row := lookup.get_csv_line()
		if row.size() > maxi(dry_col, wet_col):
			footstep_kits[int(row[dry_col])] = true
			footstep_kits[int(row[wet_col])] = true
	headers = entries.get_csv_line()
	var kit_col := headers.find("SoundKitID")
	var fdid_col := headers.find("FileDataID")
	var volume_col := headers.find("Volume")
	while not entries.eof_reached():
		var row := entries.get_csv_line()
		if row.size() > maxi(kit_col, maxi(fdid_col, volume_col)) and footstep_kits.has(int(row[kit_col])):
			entry_gain[Vector2i(int(row[kit_col]), int(row[fdid_col]))] = float(row[volume_col])

func step_has_expected_gain(player: AudioStreamPlayer, gain: float) -> bool:
	var kit_id := int(player.get_meta("sound_kit_id", 0))
	var key := Vector2i(kit_id, int(player.stream.resource_name))
	if not kit_gain.has(kit_id) or not entry_gain.has(key):
		return false
	return absf(player.volume_linear - gain * kit_gain[kit_id] * entry_gain[key]) < 0.001
