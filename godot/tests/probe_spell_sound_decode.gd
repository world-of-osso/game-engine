extends SceneTree

# The receipt audit passes a batch of exact .ogg runtime paths. Report the
# digest of the same bytes passed to the spell playback decoder.
func _initialize() -> void:
	var decoder = ClassDB.instantiate("SpellSoundDecoder")
	var args := OS.get_cmdline_user_args()
	if decoder == null or args.size() != 1 or not FileAccess.file_exists(args[0]):
		push_error("Expected the native spell decoder and a request JSON file")
		quit(1)
		return
	var requests: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(args[0]))
	var results := {}
	for fdid: String in requests:
		var bytes := FileAccess.get_file_as_bytes(requests[fdid])
		var stream: AudioStream = decoder.decode(int(fdid), false, bytes)
		if stream == null:
			results[fdid] = null
			continue
		var hash_context := HashingContext.new()
		hash_context.start(HashingContext.HASH_SHA256)
		hash_context.update(bytes)
		var kind := "mp3" if stream is AudioStreamMP3 else "ogg"
		results[fdid] = [kind, hash_context.finish().hex_encode()]
	print("SPELL_SOUND_DECODE " + JSON.stringify(results))
	quit(0)
