extends SceneTree

const FIRST := Vector3(-8949.0, 112.87991, 0.0)
const SECOND := Vector3(-8940.0, 117.38283, 0.0)
const NAME := "Reconnect Fixture"
const DISCONNECTED_MESSAGE := "You have been disconnected from the server."
const NETCODE_TIMEOUT_MS := 10000
const DISCONNECT_DEADLINE_MS := NETCODE_TIMEOUT_MS + 1500
const DIALOG_ART_WAIT_FRAMES := 120
const WAIT_MS := 60000
const CHARACTER_SELECT_TIMEOUT_MS := 60000

func _initialize() -> void:
	call_deferred("run_test")

func run_test() -> void:
	root.size = Vector2i(1920, 1080)
	var server := OS.get_environment("GODOT_TEST_SERVER")
	if not server.begins_with("127.0.0.1:") or server.ends_with(":0"):
		fail("Fixture requires its owned ephemeral loopback UDP endpoint")
		return
	var client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var error = client.connect_account(server, "fixture", "fixture", false)
	if error != "":
		fail("Initial credentials connection: " + error)
		return
	if not await wait_for_character_select(client, CHARACTER_SELECT_TIMEOUT_MS, 2):
		return
	var ui = client.get_node_or_null("CharacterSelectUI")
	var card = ui.find_child("CharCard_0", true, false) if ui != null else null
	var enter = ui.find_child("EnterWorld", true, false) if ui != null else null
	if not card is Control or not enter is Button or not card.is_visible_in_tree() or not enter.is_visible_in_tree() or enter.disabled:
		fail("Authenticated selected character card and Enter World action missing")
		return
	await click_control(card)
	await click_control(enter)
	if not await wait_for_world(client, FIRST, WAIT_MS):
		return
	var skin_error: String = client.preview_world_skin(true)
	if skin_error != "" or client.account_state().ui_skin != "Forever":
		fail("Reconnect fixture requires the Forever UI skin: " + skin_error)
		return
	var first_terrain = client.get_node_or_null("WorldTerrain")
	var first_player = client.get_node_or_null("WorldUnits/" + NAME)
	if first_terrain == null or first_player == null:
		fail("Initial world lacks terrain or selected player")
		return
	var first_terrain_id: int = first_terrain.get_instance_id()
	var first_player_id: int = first_player.get_instance_id()
	var first_water := water_identity(client)
	if first_water.is_empty():
		return
	var disconnect_started_at := Time.get_ticks_msec()
	print("FIXTURE INITIAL_READY")
	if not await wait_for_world_reset(client, first_water, WAIT_MS, disconnect_started_at):
		return
	print("FIXTURE WORLD_RESET")
	if not await wait_for_terrain_refresh(client, WAIT_MS):
		return
	print("FIXTURE TERRAIN_REFRESHED")
	if not await wait_for_world(client, SECOND, WAIT_MS):
		return
	var state: Dictionary = client.account_state()
	var terrain = client.get_node_or_null("WorldTerrain")
	var player = client.get_node_or_null("WorldUnits/" + NAME)
	if state.get("reconnect_phase") != "Inactive" or state.get("gameplay_input_allowed") != true:
		fail("Reconnect did not restore input after terrain and local player: " + str(state))
		return
	if terrain == null or terrain.get_instance_id() == first_terrain_id or terrain.get_child_count() == 0:
		fail("Reconnect reused old terrain root or has no refreshed tile")
		return
	if player == null or player.get_instance_id() == first_player_id:
		fail("Reconnect retained old local player node")
		return
	var refreshed_water := water_identity(client)
	if refreshed_water.is_empty():
		return
	if refreshed_water.node_id == first_water.node_id or refreshed_water.material_id == first_water.material_id:
		fail("Reconnect reused old water node or shader material")
		return
	if not await wait_for_water_clock(client):
		return
	if OS.get_environment("GODOT_TEST_VISUAL") == "1":
		var water_pixels = load("res://tests/adt_water_pixels.gd").new()
		var water_error: String = await water_pixels.check(self, client, "reconnect-water-isolated.png")
		if water_error != "":
			fail(water_error)
			return
		print("PASS: RECONNECT_WATER_PIXELS")
	if client.get_node("LoadingUI").visible:
		fail("Loading screen remained visible after reconnect")
		return
	var disconnect_text := client.find_child("StaticPopup1Text", true, false) as Label
	if disconnect_text != null and disconnect_text.is_visible_in_tree():
		fail("Disconnect dialog remained visible after reconnect")
		return
	print("FIXTURE RECONNECTED")
	client.free()
	quit(0)

func water_identity(client: Node) -> Dictionary:
	var water = client.get_node_or_null("WorldTerrain/Tile32_48/Water")
	if water == null:
		fail("Loaded tile 32_48 has no authored Water node")
		return {}
	for child in water.get_children():
		if child is MeshInstance3D and child.mesh != null and child.mesh.get_surface_count() > 0:
			var material = child.get_surface_override_material(0)
			if material is ShaderMaterial:
				return {
					"node_ref": weakref(water), "node_id": water.get_instance_id(),
					"material_ref": weakref(material), "material_id": material.get_instance_id()
				}
	fail("Authored Water has no nonempty mesh with a ShaderMaterial")
	return {}

func wait_for_water_clock(client: Node) -> bool:
	var clock = root.get_node("M2MaterialClock")
	var previous_time := -1.0
	var previous_sample := -1.0
	for frame in range(12):
		await process_frame
		var water = client.get_node_or_null("WorldTerrain/Tile32_48/Water")
		if water == null:
			fail("Refreshed Water disappeared during clock sampling")
			return false
		var material = water.get_child(0).get_surface_override_material(0) as ShaderMaterial
		if material == null:
			fail("Refreshed Water lost its shader material")
			return false
		var expected: float = fmod(clock.elapsed_time_ms() / 1000.0, 3600.0)
		# The shared liquid clock writes milliseconds wrapped at one hour.
		var sampled: float = clock.liquid_time_ms() / 1000.0
		if frame > 0 and absf(sampled - expected) > 0.2:
			fail("Refreshed Water clock diverged: sampled=%s expected=%s" % [sampled, expected])
			return false
		if frame > 0 and expected > previous_time and sampled > previous_sample and sampled > 0.0:
			return true
		previous_time = expected
		previous_sample = sampled
	fail("Refreshed Water did not advance with shared material clock")
	return false

func wait_for_world_reset(
	client: Node,
	first_water: Dictionary,
	timeout_ms: int,
	disconnect_started_at: int,
) -> bool:
	var deadline := Time.get_ticks_msec() + timeout_ms
	var disconnect_deadline := disconnect_started_at + DISCONNECT_DEADLINE_MS
	var disconnect_dialog_seen := false
	while Time.get_ticks_msec() < deadline:
		await process_frame
		if not disconnect_dialog_seen:
			var text := disconnect_dialog_text(client)
			if text != null:
				var elapsed := Time.get_ticks_msec() - disconnect_started_at
				if elapsed > DISCONNECT_DEADLINE_MS:
					fail("Disconnect dialog appeared after the netcode deadline: %d ms" % elapsed)
					return false
				if client.account_state().ui_skin != "Forever":
					fail("Disconnect dialog is not using the Forever UI skin")
					return false
				print("DISCONNECT_ELAPSED_MS %d (netcode timeout %d ms)" % [elapsed, NETCODE_TIMEOUT_MS])
				print("FIXTURE DISCONNECT_DIALOG")
				disconnect_dialog_seen = true
				if OS.get_environment("GODOT_TEST_VISUAL") == "1" and not await capture_disconnect_dialog(client):
					return false
			elif Time.get_ticks_msec() >= disconnect_deadline:
				fail("Disconnect dialog did not appear within %d ms: %s" % [DISCONNECT_DEADLINE_MS, str(client.account_state())])
				return false
		var state: Dictionary = client.account_state()
		if state.get("screen") == "Login":
			fail("Ordinary transport loss returned to Login rather than automatic reconnect: " + str(state))
			return false
		if state.get("reconnect_phase") != "PendingConnect":
			continue
		var terrain: Dictionary = state.terrain
		if state.unit_count != 0 or not terrain.map.is_empty() or terrain.pending_count != 0 or not terrain.parsed_tiles.is_empty():
			fail("Reconnect retained stale unit or world terrain: " + str(state))
			return false
		if client.get_node_or_null("WorldTerrain") != null or client.get_node_or_null("WorldUnits/" + NAME) != null:
			fail("Reconnect retained stale world nodes")
			return false
		if client.get_node_or_null("WorldTerrain/Tile32_48/Water") != null:
			fail("Reconnect retained old authored Water in scene tree")
			return false
		if state.get("gameplay_input_allowed") != false or state.selected_character_name != NAME:
			fail("Reconnect lost selected character or accepted gameplay input: " + str(state))
			return false
		if not disconnect_dialog_seen:
			continue
		for frame in range(120):
			if first_water.node_ref.get_ref() == null and first_water.material_ref.get_ref() == null:
				break
			await process_frame
		if first_water.node_ref.get_ref() != null or first_water.material_ref.get_ref() != null:
			fail("World reset retained old Water node or cached shader material")
			return false
		return true
	fail("No automatic reconnect phase/world reset after ordinary UDP timeout (missing phase key means old DLL): " + str(client.account_state()))
	return false

func disconnect_dialog_text(client: Node) -> Label:
	var popup_ui := client.get_node_or_null("StaticPopupUI")
	if popup_ui == null:
		return null
	var popup := popup_ui.find_child("StaticPopup1", true, false) as Control
	var text := popup_ui.find_child("StaticPopup1Text", true, false) as Label
	var accept := popup_ui.find_child("StaticPopup1Button1", true, false) as Control
	if popup == null or text == null or accept == null:
		return null
	if not popup.is_visible_in_tree() or not text.is_visible_in_tree() or text.text != DISCONNECTED_MESSAGE:
		return null
	if not accept.is_visible_in_tree():
		return null
	return text

func capture_disconnect_dialog(client: Node) -> bool:
	var directory := OS.get_environment("GODOT_TEST_SCREENSHOT_DIR")
	if directory.is_empty() or not DirAccess.dir_exists_absolute(directory):
		fail("Visual reconnect fixture requires an existing GODOT_TEST_SCREENSHOT_DIR")
		return false
	await RenderingServer.frame_post_draw
	# The dialog's border and backdrop art arrives after the text is first projected: the frame
	# that projects it is drawn bare, so wait until every part of both frames holds its art.
	var art_frames := 0
	while not dialog_art_drawn(client) and art_frames < DIALOG_ART_WAIT_FRAMES:
		await process_frame
		art_frames += 1
	if not dialog_art_drawn(client):
		fail("Disconnect dialog border/backdrop art not drawn after %d frames" % art_frames)
		return false
	await RenderingServer.frame_post_draw
	var image: Image = root.get_texture().get_image()
	if image.get_size() != Vector2i(1920, 1080):
		fail("Disconnect dialog capture must be 1920x1080, got " + str(image.get_size()))
		return false
	var popup := client.find_child("StaticPopup1", true, false) as Control
	if popup == null or not popup.is_visible_in_tree():
		fail("Visible StaticPopup1 missing from disconnect capture")
		return false
	var bounds := Rect2i(popup.get_global_rect().grow(12.0))
	var crop := image.get_region(bounds)
	if crop == null or crop.is_empty():
		fail("Disconnect dialog crop is empty: " + str(bounds))
		return false
	crop.resize(crop.get_width() * 3, crop.get_height() * 3, Image.INTERPOLATE_NEAREST)
	var full_path := directory.path_join("disconnect-dialog.png")
	var crop_path := directory.path_join("disconnect-dialog-3x.png")
	if image.save_png(full_path) != OK or crop.save_png(crop_path) != OK:
		fail("Could not save disconnect dialog captures: " + full_path + " and " + crop_path)
		return false
	print("DISCONNECT_DIALOG_CAPTURED full=" + full_path + " crop=" + crop_path + " bounds=" + str(bounds))
	return true

## Whether StaticPopup1Border and StaticPopup1Background are present and every texture part under them has art.
func dialog_art_drawn(client: Node) -> bool:
	for name in ["StaticPopup1Border", "StaticPopup1Background"]:
		var frame := client.find_child(name, true, false)
		if frame == null or texture_parts(frame) == 0 or untextured_parts(frame) > 0:
			return false
	return true

func texture_parts(node: Node) -> int:
	var count := 1 if node is TextureRect else 0
	for child in node.get_children():
		count += texture_parts(child)
	return count

func untextured_parts(node: Node) -> int:
	var count := 1 if node is TextureRect and node.texture == null else 0
	for child in node.get_children():
		count += untextured_parts(child)
	return count

func wait_for_terrain_refresh(client: Node, timeout_ms: int) -> bool:
	var deadline := Time.get_ticks_msec() + timeout_ms
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var state: Dictionary = client.account_state()
		if state.get("reconnect_phase") != "AwaitingWorld":
			continue
		var terrain: Dictionary = state.terrain
		if terrain.map != "azeroth":
			continue
		if state.selected_character_name != NAME or state.selected_character_id != 17:
			fail("Reordered roster changed selected character: " + str(state))
			return false
		if state.unit_count != 0 or state.get("gameplay_input_allowed") != false:
			fail("Gameplay resumed before reconnect local unit: " + str(state))
			return false
		return true
	fail("No automatic token authentication, selected character, and terrain refresh: " + str(client.account_state()))
	return false

func wait_for_character_select(client: Node, timeout_ms: int, expected_count: int) -> bool:
	var deadline := Time.get_ticks_msec() + timeout_ms
	var saw_character_select := false
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var state: Dictionary = client.account_state()
		if state.screen != "CharacterSelect":
			continue
		saw_character_select = true
		if not state.reply_received or state.character_count != expected_count:
			fail("Initial credentials login did not populate the expected roster: " + str(state))
			return false
		var ui = client.get_node_or_null("CharacterSelectUI")
		var card = ui.find_child("CharCard_0", true, false) if ui != null else null
		var enter = ui.find_child("EnterWorld", true, false) if ui != null else null
		if card is Control and enter is Button:
			if card.is_visible_in_tree() and enter.is_visible_in_tree() and not enter.disabled:
				return true
	if saw_character_select:
		fail("Timed out waiting for the revealed character card and enabled Enter World: " + str(client.account_state()))
	else:
		fail("Timed out waiting for authenticated CharacterSelect: " + str(client.account_state()))
	return false

func wait_for_world(client: Node, position: Vector3, timeout_ms: int) -> bool:
	var deadline := Time.get_ticks_msec() + timeout_ms
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var state: Dictionary = client.account_state()
		if state.screen != "InWorld" or state.selected_character_name != NAME or state.unit_count != 1:
			continue
		var terrain: Dictionary = state.terrain
		if terrain.map != "azeroth" or terrain.pending_count != 0 or not terrain.failures.is_empty() or terrain.parsed_tiles.is_empty():
			continue
		var tile_root = client.get_node_or_null("WorldTerrain")
		var player = client.get_node_or_null("WorldUnits/" + NAME) as Node3D
		if tile_root == null or tile_root.get_child_count() == 0 or player == null:
			continue
		if Vector2(player.position.x, player.position.z).distance_to(Vector2(position.x, position.z)) > 0.5:
			continue
		var ground = client.terrain_height_at(player.position.x, player.position.z)
		if ground == null or absf(player.position.y - float(ground)) >= 0.3:
			continue
		for tile in terrain.parsed_tiles:
			if tile.chunk_count <= 0 or not FileAccess.file_exists(tile.root_path):
				fail("World tile lacks parsed geometry or asset cache file: " + str(tile))
				return false
		return true
	fail("Timed out waiting for selected grounded player and refreshed world near " + str(position) + ": " + str(client.account_state()))
	return false

func click_control(control: Control) -> void:
	var point := control.get_global_rect().get_center()
	var press := InputEventMouseButton.new()
	press.position = point
	press.button_index = MOUSE_BUTTON_LEFT
	press.pressed = true
	root.push_input(press, true)
	await process_frame
	var release := InputEventMouseButton.new()
	release.position = point
	release.button_index = MOUSE_BUTTON_LEFT
	release.pressed = false
	root.push_input(release, true)
	await process_frame
	await process_frame

func fail(message: String) -> void:
	push_error(message)
	quit(1)
