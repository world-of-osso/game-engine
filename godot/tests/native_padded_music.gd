extends SceneTree

# The exact original Retail files have 522 and 417 bytes of leading padding.
# ffprobe -count_frames reports the duration, sample rate, and decoded frame count.
const TRACKS := [
	{"fdid": 53279, "pad": 522, "zone": 1, "duration": 110.739450, "frames": 4239},
	{"fdid": 53301, "pad": 417, "zone": 2, "duration": 55.361438, "frames": 2119},
]
const MPEG1_LAYER3_SAMPLES := 1152
const SAMPLE_RATE := 44100

func fail(message: String) -> void:
	push_error(message)
	quit(1)

func _initialize() -> void:
	call_deferred("run_test")

func write_bytes(path: String, bytes: PackedByteArray) -> bool:
	var file := FileAccess.open(path, FileAccess.WRITE)
	if file == null:
		return false
	file.store_buffer(bytes)
	return true

func prepare_fixture(source: String, fixture: String) -> bool:
	if DirAccess.make_dir_recursive_absolute(fixture + "/music") != OK:
		return false
	var links := "fdid,a,enabled,b,c,d,e,f,g,area_id,h,i\n"
	for track in TRACKS:
		var relative := "/music/%d.mp3" % track.fdid
		var raw := FileAccess.get_file_as_bytes(source + relative)
		var zero_count := 0
		for byte in raw:
			if byte != 0:
				break
			zero_count += 1
		if raw.is_empty() or zero_count != track.pad or not write_bytes(fixture + relative, raw):
			return false
		links += "%d,0,1,0,0,0,0,0,0,%d,0,0\n" % [track.fdid, track.zone]
	# Empty and all-zero data cannot be admitted as an MP3 stream.
	if not write_bytes(fixture + "/music/1.mp3", PackedByteArray()):
		return false
	var zero := PackedByteArray()
	zero.resize(1024)
	if not write_bytes(fixture + "/music/2.mp3", zero):
		return false
	links += "1,0,1,0,0,0,0,0,0,3,0,0\n2,0,1,0,0,0,0,0,0,4,0,0\n"
	return write_bytes(fixture + "/music_zone_links.csv", links.to_utf8_buffer()) and write_bytes(fixture + "/music_manifest.csv", "fdid,extracted,wow_path,area_ids\n".to_utf8_buffer())

func run_test() -> void:
	var source := OS.get_environment("GAME_ENGINE_DATA_ROOT")
	var fixture := OS.get_environment("GAME_ENGINE_PADDED_MUSIC_FIXTURE")
	if source.is_empty() or fixture.is_empty() or not prepare_fixture(source, fixture):
		fail("Need exact music fixtures and a separate writable fixture directory")
		return
	if not ClassDB.class_exists("NativeSound"):
		fail("NativeSound production node missing")
		return
	var sound: Node = ClassDB.instantiate("NativeSound")
	get_root().add_child(sound)
	if not sound.configure(fixture):
		fail("Padded music fixture catalog rejected")
		return
	var player := sound.get_node("Music") as AudioStreamPlayer
	for track in TRACKS:
		if not sound.sync_options(track.zone, 1.0, 1.0, 0.0, true, false) or not player.is_playing():
			fail("Native loader refused padded MP3 %d" % track.fdid)
			return
		var mp3 := player.stream as AudioStreamMP3
		if mp3 == null or mp3.resource_name != str(track.fdid):
			fail("Wrong native stream for %d" % track.fdid)
			return
		if mp3.data != FileAccess.get_file_as_bytes(source + "/music/%d.mp3" % track.fdid):
			fail("Native loader modified authenticated MP3 bytes")
			return
		var duration := mp3.get_length()
		if duration <= 0.0 or absf(duration - track.duration) > 0.03:
			fail("Decoded MP3 duration differs from ffprobe: %d %.8f vs %.8f" % [track.fdid, duration, track.duration])
			return
		# Godot does not publish MP3 sampling rate. Its decoded length is
		# sample_count / decoder_hz; ffprobe's independently counted MPEG1
		# Layer III frames supply the exact sample count (1152 per frame).
		var decoded_rate := roundi(float(track.frames * MPEG1_LAYER3_SAMPLES) / duration)
		if decoded_rate != SAMPLE_RATE:
			fail("Decoded sample rate differs from ffprobe: %d %d Hz" % [track.fdid, decoded_rate])
			return
		print("VERIFIED native padded MP3 fdid=%d pad=%d duration=%.8f derived_rate=%d" % [track.fdid, track.pad, duration, decoded_rate])
	for zone in [3, 4]:
		if sound.sync_options(zone, 1.0, 1.0, 0.0, true, false) or player.is_playing():
			fail("Empty or all-zero MP3 data was accepted")
			return
	sound.queue_free()
	await process_frame
	print("PASS: native padded MP3 decoder duration and sampling-rate proof")
	quit(0)
