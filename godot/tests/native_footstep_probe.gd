extends RefCounted

# The observed kit, not the filename, defines the emitter's gain.
var kit_gain := {}

func check(tree: SceneTree, client: Node, locomotion: RefCounted) -> String:
	read_kit_gains()
	var sound := client.get_node_or_null("NativeSound")
	var footsteps := sound.get_node_or_null("Footsteps") if sound != null else null
	if footsteps == null:
		return "NativeSound has no owned spatial Footsteps channel"
	for frame in range(12):
		await tree.process_frame
	if footsteps.get_child_count() != 0:
		return "Idle Stand emitted a footstep"
	var error: String = await check_run(tree, locomotion, footsteps, 0.8, true)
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
					error = "Run footstep ignored SoundKit/entry/master/effects gain: " + str(child.volume_linear)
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

func read_kit_gains() -> void:
	var root := ProjectSettings.globalize_path("res://../data/db2/active/")
	var kits := FileAccess.open(root.path_join("SoundKit.csv"), FileAccess.READ)
	var headers := kits.get_csv_line()
	var id_col := headers.find("ID")
	var gain_col := headers.find("VolumeFloat")
	while not kits.eof_reached():
		var row := kits.get_csv_line()
		if row.size() > gain_col:
			kit_gain[int(row[id_col])] = float(row[gain_col])

func step_has_expected_gain(player: AudioStreamPlayer, gain: float) -> bool:
	var kit_id := str(player.name).trim_prefix("FootstepKit").to_int()
	# 70448 FootstepTerrainLookup's dry kit entries all carry Volume=1.
	return kit_gain.has(kit_id) and absf(player.volume_linear - gain * kit_gain[kit_id]) < 0.001
