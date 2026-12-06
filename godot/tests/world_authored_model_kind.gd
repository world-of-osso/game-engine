extends "res://tests/world_sound_flow.gd"

func run_test() -> void:
	root.size = Vector2i(1280, 720)
	var endpoint := OS.get_environment("GODOT_TEST_SERVER")
	if not endpoint.begins_with("127.0.0.1:") or endpoint.ends_with(":0"):
		fail("WMO fixture requires owned loopback endpoint")
		return
	var client: Node = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	if not await wait_screen(client, "Loading", 180000):
		return
	print("FIXTURE WMO_LOADING")
	if not await wait_world(client):
		return
	if client.account_state().ui_skin != "Forever":
		fail("WMO fixture requires Forever skin")
		return
	var deadline := Time.get_ticks_msec() + 60000
	var tower: Node3D
	var controls_ready := false
	while Time.get_ticks_msec() < deadline:
		await process_frame
		tower = game_object_model(client, 20816, 628, 106869)
		var transport := game_object_model(client, 20808, 3015, 116317)
		var m2 := game_object_model(client, 202588, 2690, 200010)
		if tower != null and transport != null and m2 != null:
			if tower.find_children("*", "MeshInstance3D", true, false).is_empty():
				continue
			if transport.find_children("*", "CollisionShape3D", true, false).is_empty():
				fail("Type 15 transport lacks authored floor collision")
				return
			if m2.find_children("*", "MeshInstance3D", true, false).is_empty():
				continue
			if game_object_model(client, 190790, 7541, 106877) != null:
				fail("Nonrenderable type 33 requested a model")
				return
			controls_ready = true
			break
	if not controls_ready:
		fail("GO WMO, M2 or transport control did not render")
		return
	if not await capture_tower(client, tower):
		return
	print("FIXTURE WMO_GO_DONE")
	deadline = Time.get_ticks_msec() + 60000
	var aura_shown := false
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var effect := client.find_child("SpellEffect4928485", true, false) as Node3D
		var m2_effect := client.find_child("SpellEffect960850", true, false) as Node3D
		if effect == null or m2_effect == null:
			continue
		if m2_effect.find_children("*", "MeshInstance3D", true, false).is_empty():
			fail("Ordinary spell M2 control has no meshes")
			return
		if effect.position.length() > 0.001:
			fail("Airship WMO did not preserve zero authored attachment offset")
			return
		if effect.find_children("*", "MeshInstance3D", true, false).is_empty():
			fail("WMO aura has no rendered meshes")
			return
		aura_shown = true
		print("FIXTURE WMO_AURA_SHOWN")
		break
	if not aura_shown:
		fail("Authored airship spell aura did not attach WMO")
		return
	deadline = Time.get_ticks_msec() + 15000
	while Time.get_ticks_msec() < deadline:
		await process_frame
		if client.find_child("SpellEffect4928485", true, false) == null and client.find_child("SpellEffect960850", true, false) == null:
			print("FIXTURE WMO_DONE")
			client.queue_free()
			for frame in 10:
				await process_frame
				await RenderingServer.frame_post_draw
			quit(0)
			return
	fail("WMO aura did not detach when the owner aura ended")

func game_object_model(client: Node, entry: int, display: int, fdid: int) -> Node3D:
	for node in client.find_children("*", "Node3D", true, false):
		if int(node.get_meta("game_object_entry", 0)) != entry:
			continue
		if int(node.get_meta("game_object_display_id", 0)) != display:
			continue
		var model := node.get_node_or_null("GameObjectModel") as Node3D
		if model != null and int(model.get_meta("model_file_data_id", 0)) == fdid:
			return model
	return null

func capture_tower(client: Node, tower: Node3D) -> bool:
	var bounds: AABB = tower.get_meta("m2_bounds")
	var center := tower.to_global(bounds.get_center())
	var camera := Camera3D.new()
	var world_viewport := tower.get_viewport()
	# The normal CameraController calls make_current every client process frame.
	# Freeze only the client processing while framing the already-replicated GO.
	client.set_process(false)
	world_viewport.add_child(camera)
	camera.far = 1000.0
	camera.global_position = center + Vector3(20.0, 100.0, 70.0)
	camera.look_at(center)
	print("WMO_GO_POSE origin=", tower.global_position, " bounds=", bounds, " center=", center, " camera=", camera.global_position)
	for frame in 60:
		await process_frame
		camera.current = true
		await RenderingServer.frame_post_draw
	if world_viewport.get_camera_3d() != camera:
		fail("WMO capture camera is not the world viewport camera")
		return false
	var shot := OS.get_environment("WMO_GO_SCREENSHOT")
	if shot.is_empty() or root.get_texture().get_image().save_png(shot) != OK:
		fail("WMO GO screenshot write failed")
		return false
	print("WMO_GO_CAPTURE display=628 fdid=106869 meshes=", tower.find_children("*", "MeshInstance3D", true, false).size(), " path=", shot)
	camera.queue_free()
	client.set_process(true)
	return true
