extends SceneTree

func _initialize() -> void:
	call_deferred("capture")

func capture() -> void:
	var output := OS.get_environment("GODOT_PARTY_METER_CAPTURE")
	if output.is_empty():
		push_error("GODOT_PARTY_METER_CAPTURE is required")
		quit(1)
		return
	root.size = Vector2i(1920, 1080)
	var ui = ClassDB.instantiate("RegistryUi")
	root.add_child(ui)
	var error: String = ui.call("show_forever_party_meter_layout_preview")
	if not error.is_empty():
		push_error(error)
		quit(1)
		return
	for frame in range(120):
		await process_frame
		await RenderingServer.frame_post_draw
	var image := root.get_texture().get_image()
	if image.get_size() != Vector2i(1920, 1080):
		push_error("Capture requires a 1920x1080 framebuffer: " + str(image.get_size()))
		quit(1)
		return
	var party = ui.find_child("CompactPartyFrame", true, false)
	var meter = ui.find_child("DamageMeter", true, false)
	var chat = ui.find_child("ChatFrame1", true, false)
	if party == null or meter == null or chat == null:
		push_error("Capture is missing a party, meter, or chat root")
		quit(1)
		return
	var report := {
		"resolution": [1920, 1080],
		"party": rect(party),
		"damage_meter": rect(meter),
		"chat": rect(chat),
	}
	if image.save_png(output) != OK:
		push_error("Cannot save capture: " + output)
		quit(1)
		return
	var json := FileAccess.open(output.get_basename() + ".json", FileAccess.WRITE)
	if json == null:
		push_error("Cannot save geometry report beside capture")
		quit(1)
		return
	json.store_string(JSON.stringify(report, "\t"))
	print("PARTY_METER_CAPTURE ", JSON.stringify(report))
	quit(0)

func rect(control: Control) -> Array:
	var bounds := control.get_global_rect()
	return [bounds.position.x, bounds.position.y, bounds.size.x, bounds.size.y]
