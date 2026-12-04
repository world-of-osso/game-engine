extends SceneTree

# Nonzero-frequency variants reached by the selected Human Warrior ADT/WMO surfaces.
const EXPECTED := {42565: 20, 42567: 19, 42568: 20, 42570: 20, 42571: 20, 42572: 15, 42787: 20, 43088: 20, 57571: 20}

func _initialize() -> void:
	call_deferred("run_test")

func fail(message: String) -> void:
	push_error(message)
	quit(1)

func run_test() -> void:
	var sound: Node = ClassDB.instantiate("NativeSound")
	root.add_child(sound)
	var data := ProjectSettings.globalize_path("res://../data")
	if not sound.configure(data) or not sound.configure_footsteps(data):
		fail("Exact native footstep catalog rejected")
		return
	var catalog := FileAccess.open(data.path_join("db2/active/SoundKitEntry.csv"), FileAccess.READ)
	if catalog == null:
		fail("Missing exact SoundKitEntry catalog")
		return
	var header := catalog.get_csv_line()
	var kit_column := header.find("SoundKitID")
	var fdid_column := header.find("FileDataID")
	var frequency_column := header.find("Frequency")
	if min(kit_column, fdid_column, frequency_column) < 0:
		fail("Missing required SoundKitEntry header")
		return
	var files := {}
	var counts := {}
	while not catalog.eof_reached():
		var row := catalog.get_csv_line()
		if row.size() <= max(kit_column, fdid_column, frequency_column):
			continue
		var kit := int(row[kit_column])
		if not EXPECTED.has(kit) or int(row[frequency_column]) == 0:
			continue
		var fdid := int(row[fdid_column])
		if not files.has(fdid):
			files[fdid] = true
			var path := data.path_join("sounds/%d.ogg" % fdid)
			var bytes := FileAccess.get_file_as_bytes(path)
			if bytes.size() < 4 or bytes.slice(0, 4).get_string_from_ascii() != "OggS":
				fail("Missing or invalid exact Ogg payload: " + path)
				return
			var stream := AudioStreamOggVorbis.load_from_buffer(bytes)
			if stream == null or stream.get_length() <= 0.0:
				fail("Godot Ogg decoder rejected: " + path)
				return
		counts[kit] = counts.get(kit, 0) + 1
	if counts != EXPECTED or files.size() != 174:
		fail("Wrong bounded footstep payload cohort: %s unique=%d" % [counts, files.size()])
		return
	sound.queue_free()
	await process_frame
	print("PASS: native footstep catalog and all 174 exact Ogg payloads decoded (9 kits)")
	quit(0)
