extends SceneTree

# All root zones intersecting the nine Northshire certification tiles.
const TRACKS := {
	12: ["53492", "53493", "53494"],
	46: ["441531", "441532", "441533", "441534", "441610", "441611"],
	1519: ["53202", "53203", "53204", "53205", "53206", "53207", "53208", "53209", "772730", "772731"],
}

func _initialize() -> void:
	call_deferred("run_test")

func fail(message: String) -> void:
	push_error(message)
	quit(1)

func run_test() -> void:
	if not ClassDB.class_exists("NativeSound"):
		fail("NativeSound production node missing")
		return
	var sound: Node = ClassDB.instantiate("NativeSound")
	get_root().add_child(sound)
	if not sound.configure(ProjectSettings.globalize_path("res://../data")):
		fail("Exact native sound catalog rejected")
		return
	var music := sound.get_node("Music") as AudioStreamPlayer
	var ambient := sound.get_node("Ambient") as AudioStreamPlayer
	for zone in TRACKS:
		var played: Array[String] = []
		for index in TRACKS[zone].size():
			if not sound.sync_options(zone, 1.0, 1.0, 1.0, true, false):
				fail("Native zone %d failed to play track %d" % [zone, index])
				return
			if not music.is_playing() or music.stream == null or music.stream.get_length() <= 0.0 or ambient.is_playing():
				fail("Zone %d has no decoded playing music or unexpected ambience" % zone)
				return
			played.append(music.stream.resource_name)
			print("zone=%d track=%s duration=%.3f" % [zone, music.stream.resource_name, music.stream.get_length()])
			# Change zone without waiting for a full track; the native cursor retains its position.
			if not sound.sync_options(-1, 1.0, 1.0, 1.0, true, false) or music.is_playing():
				fail("Leaving zone did not stop music")
				return
		played.sort()
		if played != TRACKS[zone]:
			fail("Zone %d wrong track cohort: %s" % [zone, played])
			return
	sound.queue_free()
	await process_frame
	print("PASS: 19 native decoded and scheduled zone music tracks across zones 12, 46, and 1519")
	quit(0)
