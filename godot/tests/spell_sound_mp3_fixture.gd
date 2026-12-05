extends SceneTree

# The two archived Retail 12.1.5.70448 spell sounds (SoundKits 3402 and 9795)
# are staged unchanged under the native .ogg paths in a private data root.
func _initialize() -> void:
	call_deferred("run_test")

func run_test() -> void:
	var args := OS.get_cmdline_user_args()
	var decoder = ClassDB.instantiate("SpellSoundDecoder")
	if args.size() != 1 or decoder == null:
		fail("Pass the private spell fixture data root; native decoder required")
		return
	var ckeys := {53201: "458a60708f4d381fe0534dedf47a6c8e", 53458: "85e07003015c4a524fd544b4f3fb6de4"}
	for fdid in ckeys:
		var path := args[0].path_join("sounds/spells/%d.ogg" % fdid)
		var bytes := FileAccess.get_file_as_bytes(path)
		var hash_context := HashingContext.new()
		hash_context.start(HashingContext.HASH_MD5)
		hash_context.update(bytes)
		if hash_context.finish().hex_encode() != ckeys[fdid]:
			fail("Wrong content key for real spell sound " + path)
			return
		var stream: AudioStream = decoder.decode(fdid, false, bytes)
		if not stream is AudioStreamMP3 or stream.get_length() <= 0.0:
			fail("Expected positive-duration MP3 for " + path)
			return
		var player := AudioStreamPlayer3D.new()
		root.add_child(player)
		player.stream = stream
		player.play()
		await process_frame
		if not player.playing or not player.stream is AudioStreamMP3:
			fail("MP3 playback did not start for " + path)
			return
		print("SPELL_MP3_PLAY fdid=%d class=%s duration=%.3f" % [fdid, player.stream.get_class(), stream.get_length()])
		player.stop()
		player.stream = null
		player.queue_free()
		await process_frame
		var looping: AudioStream = decoder.decode(fdid, true, bytes)
		if not looping is AudioStreamMP3 or not looping.loop:
			fail("MP3 loop policy did not survive decoding")
			return
	# AudioServer retires stopped playback on its own mix cycle.
	await create_timer(0.1).timeout
	quit(0)

func fail(message: String) -> void:
	push_error(message)
	quit(1)
