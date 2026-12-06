extends "res://tests/spell_overrides_live.gd"

## Private-realm acceptance for the production area-trigger renderer. No preview kits.
## The runner stages the character on the authored Karazhan rug or Stormwind stairs/wall.
const DECAY := 43265
const CONSECRATION := 26573
const PRIVATE_SERVER := "127.0.0.1:5986"
var drape_case := ""
var spell := 0
var model_name := ""

func run_test() -> void:
	Engine.max_fps = 30
	root.size = Vector2i(1280, 720)
	var account := OS.get_environment("DRAPE_ACCOUNT")
	character = OS.get_environment("DRAPE_CHARACTER")
	shots = OS.get_environment("DRAPE_SHOTS")
	drape_case = OS.get_environment("DRAPE_CASE")
	spell = OS.get_environment("DRAPE_SPELL").to_int()
	if not account.begins_with("fb_grounddrape_") or character == "" or shots == "" or not spell in [DECAY, CONSECRATION]:
		fail("Owned account, character, spell and screenshot destination required")
		return
	if not drape_case in ["carpet-full", "carpet-full-large", "carpet-edge", "steps", "wall"]:
		fail("Unknown drape case: " + drape_case)
		return
	skin = "forever"
	model_name = "SpellEffect1522961" if spell == DECAY else "SpellEffect1248077"
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var error: String = client.connect_account(PRIVATE_SERVER, account, PASSWORD, false)
	if error != "":
		fail(error)
		return
	if not await enter_drape_world():
		return
	if client.preview_world_skin(true) != "" or client.account_state().ui_skin != "Forever":
		fail("Forever interface unavailable")
		return
	player = client.get_node("WorldUnits/" + character) as Node3D
	client.set_world_minutes(720.0)
	client.set_camera_orbit(PI, -0.4, 10.0)
	var ready := OS.get_environment("DRAPE_READY_FILE")
	var continued := OS.get_environment("DRAPE_CONTINUE_FILE")
	if ready == "" or continued == "" or FileAccess.file_exists(ready) or FileAccess.file_exists(continued):
		fail("Fresh online spell-setup barrier paths required")
		return
	var signal_file := FileAccess.open(ready, FileAccess.WRITE)
	if signal_file == null:
		fail("Could not signal online spell setup")
		return
	signal_file.store_string(character)
	signal_file.close()
	if not await wait_until(func(): return FileAccess.file_exists(continued), 120000, "admin learned spell online"):
		return
	if not await wait_until(func(): return client.spells_state().catalog_ready and client.spells_state().known.has(spell), 60000, "known spell and catalog"):
		return
	var planned := OS.get_environment("DRAPE_POSITION").split(",")
	if planned.size() == 3:
		var expected := Vector3(planned[0].to_float(), planned[1].to_float(), planned[2].to_float())
		if not await wait_until(func(): return player.global_position.distance_to(expected) < 2.0, 120000, "server-authoritative scenario position"):
			return
	if not await wait_until(objects_idle, 240000, "surrounding rendered world"):
		return
	var target := player.global_position
	if drape_case.begins_with("carpet"):
		var rug_name := OS.get_environment("DRAPE_RUG_NODE")
		if rug_name == "":
			rug_name = "WmoDoodad294" # Karazhan's purple rug.
		var rug := client.find_child(rug_name, true, false) as Node3D
		if rug == null or rug.global_position.distance_to(target) > 15.0:
			fail("Authored rug %s is absent near player %s (rug %s)" % [rug_name, target, rug.global_position if rug != null else "not drawn"])
			return
		print("RUG world=", rug.global_transform, " player=", target)
	var probe: Dictionary = client.preview_probe_surface(target.x, target.z, target.y)
	print("GROUND_DRAPE_CASE ", drape_case, " spell=", spell, " point=", target, " surface=", probe)
	# A ramp collision floor may sit millimetres above a visible tread. The query
	# then has no hit at the anchor, but the production mesh samples every column.
	if is_nan(probe.floor) or (drape_case != "steps" and is_nan(probe.surface)):
		fail("No usable receiver at the actual player's position")
		return
	var observer := Camera3D.new()
	root.add_child(observer)
	var eye := target + Vector3(3.6, 3.6, 4.8)
	if drape_case == "wall":
		eye = target + Vector3(-7.5, 9.4, 1.0)
	elif drape_case == "steps":
		eye = target + Vector3(8.0, 5.0, 4.0)
	elif drape_case.begins_with("carpet"):
		eye = target + Vector3(5.0, 8.0, 5.0)
	observer.position = eye
	observer.look_at(target)
	await capture_receiver(observer, drape_case + "-" + str(spell) + "-before")
	await wait_frames(2) # The native camera becomes current again before cursor input.
	var before: int = client.spells_state().sent.size()
	error = client.use_spell(spell)
	if error != "":
		fail("Cast request: " + error)
		return
	if client.spells_state().sent.size() == before:
		# A real ground cursor must submit the destination through the game's world input.
		var at := root.get_camera_3d().unproject_position(target + Vector3(0.2, 0.0, 0.0))
		root.notify_mouse_entered()
		await pointer(at)
		if not await wait_until(func():
			var reticle := client.get_node_or_null("GroundSpellReticle") as Node3D
			return reticle != null and reticle.visible
		, 5000, "ground spell reticle"):
			return
		await mouse(at, MOUSE_BUTTON_LEFT, true)
		await mouse(at, MOUSE_BUTTON_LEFT, false)
	if not await wait_until(func(): return client.spells_state().sent.size() == before + 1, 5000, "spell intent sent"):
		return
	if not await wait_until(func(): return not draped_meshes().is_empty(), 20000, "visible draped area trigger mesh"):
		return
	var meshes := draped_meshes()
	print("GROUND_DRAPE_ACTUAL_MESHES ", meshes.size(), " state=", client.spell_visuals_state())
	for mesh in meshes:
		var box: AABB = mesh.get_aabb()
		print("GROUND_DRAPE_MESH ", mesh.name, " vertices=", mesh.mesh.surface_get_array_len(0), " bounds=", box, " placement=", mesh.global_transform)
	# Authored opacity fades in during the first 600 ms. Keep the same receiver view.
	await wait_frames(24)
	await capture(drape_case + "-" + str(spell) + "-live")
	await capture_receiver(observer, drape_case + "-" + str(spell) + "-receiver")
	if ClassDB.class_exists("RebuildCounters"):
		ClassDB.class_call_static("RebuildCounters", "take")
		await wait_frames(10)
		var counts: Dictionary = ClassDB.class_call_static("RebuildCounters", "take")
		print("GROUND_DRAPE_REBUILD_WINDOW ", counts)
		if counts.counts.mesh_build > 0 and "drape" in str(counts.sites.get("mesh_build", "")):
			fail("Steady frames rebuilt a draped mesh")
			return
	else:
		fail("Native rebuild counters unavailable")
		return
	print("GROUND_DRAPE_LIVE PASS case=", drape_case, " spell=", spell, " skin=Forever")
	client.free()
	quit(0)

## The world camera calls make_current in every process frame. Switch only after that
## update, immediately before drawing; leave the production world and UI in place.
func capture_receiver(observer: Camera3D, label: String) -> void:
	await RenderingServer.frame_pre_draw
	observer.make_current()
	print("RECEIVER_CAMERA ", root.get_camera_3d().global_transform)
	await capture(label)

## Wait for the actual roster's reveal and enabled button before delivering input.
func enter_drape_world() -> bool:
	if not await wait_until(func():
		var state: Dictionary = client.account_state()
		var ui := client.get_node_or_null("CharacterSelectUI")
		if not state.reply_received or state.screen != "CharacterSelect" or state.character_count != 1 or ui == null:
			return false
		var enter := ui.find_child("EnterWorld", true, false) as BaseButton
		return enter != null and enter.is_visible_in_tree() and not enter.disabled
	, 120000, "revealed roster and enabled EnterWorld"):
		return false
	var ui := client.get_node("CharacterSelectUI")
	var roster_name := ui.find_child("CharCard_0Name", true, false) as Label
	if roster_name == null or roster_name.text != character:
		fail("The roster does not contain " + character)
		return false
	var enter := ui.find_child("EnterWorld", true, false) as BaseButton
	var at := enter.get_global_rect().get_center()
	root.notify_mouse_entered()
	await pointer(at)
	await mouse(at, MOUSE_BUTTON_LEFT, true)
	await mouse(at, MOUSE_BUTTON_LEFT, false)
	if not await wait_until(func():
		var state: Dictionary = client.account_state()
		return state.screen == "InWorld" and state.selected_character_name == character and state.local_server_position != null and state.terrain.pending_count == 0 and not state.terrain.parsed_tiles.is_empty()
	, 240000, "enter named private character"):
		return false
	await wait_frames(60)
	return true

func objects_idle() -> bool:
	var state: Dictionary = JSON.parse_string(client.preview_objects_debug())
	return state.waiting_assets == 0 and state.pending == 0 and state.loading == 0 and state.waiting == 0 and state.spawned_wmos > 0

func draped_meshes() -> Array[MeshInstance3D]:
	var result: Array[MeshInstance3D] = []
	for anchor in root.find_children("AreaTrigger*", "", true, false):
		for model in anchor.find_children(model_name, "", true, false):
			for instance in model.find_children("*", "MeshInstance3D", true, false):
				var mesh := instance as MeshInstance3D
				if mesh.is_visible_in_tree() and mesh.mesh != null and mesh.mesh.surface_get_array_len(0) > 64:
					result.append(mesh)
	return result
