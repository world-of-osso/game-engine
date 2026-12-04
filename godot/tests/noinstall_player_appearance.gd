extends SceneTree

# Selected Human Warrior body/customization only; equipment joins are a separate proof.
func _initialize() -> void:
	call_deferred("run")

func run() -> void:
	var loader := WowAssetLoader.new()
	if loader.asset_runtime_status().mode != "ExtractedOnly":
		fail("Player appearance fixture requires extracted-only")
		return
	var request := loader.load_player_customized(1, 0, 1, [], {})
	if not request.has("node"):
		fail(str(request.get("error", "no player model")))
		return
	var node: Node = request["node"]
	root.add_child(node)
	await process_frame
	node.free()
	if loader.asset_runtime_status().forbidden_casc_accesses != 0:
		fail("Player appearance requested forbidden CASC access")
		return
	print("PASS: selected Human Warrior body and customization from prebuilt player appearance caches")
	quit(0)

func fail(message: String) -> void:
	push_error("NOINSTALL_PLAYER_APPEARANCE: " + message)
	quit(1)
