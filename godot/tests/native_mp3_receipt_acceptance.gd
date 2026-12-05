extends SceneTree

# The receipt producer uses this same production loader, not a second MP3
# parser. Its private catalog assigns one zone to each candidate path.
const BATCH_SIZE := 32

func _initialize() -> void:
	call_deferred("run_test")

func run_test() -> void:
	var root := OS.get_environment("GAME_ENGINE_MP3_RECEIPT_FIXTURE")
	var count := int(OS.get_environment("GAME_ENGINE_MP3_RECEIPT_COUNT"))
	if root.is_empty() or count <= 0 or not ClassDB.class_exists("NativeSound"):
		push_error("Missing native MP3 receipt fixture or production extension")
		quit(1)
		return
	var output := FileAccess.open(root + "/results.jsonl", FileAccess.WRITE)
	if output == null:
		quit(1)
		return
	var sound: Node = ClassDB.instantiate("NativeSound")
	get_root().add_child(sound)
	var player := sound.get_node("Music") as AudioStreamPlayer
	for index in range(1, count + 1):
		# Configure clears the stream cache. Bound decoded data retained at once.
		if (index - 1) % BATCH_SIZE == 0 and not sound.configure(root):
			push_error("Native MP3 receipt fixture catalog rejected")
			quit(1)
			return
		var loaded: bool = sound.sync_options(index, 0.0, 1.0, 0.0, true, false)
		var mp3 := player.stream as AudioStreamMP3 if loaded and player.is_playing() else null
		var duration := mp3.get_length() if mp3 != null else 0.0
		var raw := FileAccess.get_file_as_bytes(root + "/music/%d.mp3" % index)
		var exact := mp3 != null and mp3.resource_name == str(index) and mp3.data == raw
		var accepted := exact and duration > 0.0
		output.store_line(JSON.stringify({"index": index, "accepted": accepted, "decoded_seconds": duration, "exact_bytes": exact}))
	output.close()
	sound.queue_free()
	await process_frame
	quit(0)
