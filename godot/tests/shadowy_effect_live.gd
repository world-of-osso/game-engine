extends "res://tests/spell_overrides_live.gd"

## Private Forever capture: a real Paladin Consecration starts caster kit 59536.
const CONSECRATION := 26573
const SHADOWY_KIT := 59536

var local_id := 0

func run_test() -> void:
	Engine.max_fps = 30
	root.size = Vector2i(1920, 1080)
	var server := OS.get_environment("GODOT_TEST_SERVER")
	var account := OS.get_environment("SHADOWY_ACCOUNT")
	character = OS.get_environment("SHADOWY_CHARACTER")
	shots = OS.get_environment("SHADOWY_SHOTS")
	var ready_path := OS.get_environment("SHADOWY_READY_FILE")
	var continue_path := OS.get_environment("SHADOWY_CONTINUE_FILE")
	if server == "" or server.ends_with(":5000") or not account.begins_with("fb_shadowy_") or character == "" or shots == "" or ready_path == "" or continue_path == "":
		fail("Use the owned private server, fb_shadowy_* account, character and capture directory")
		return
	DirAccess.make_dir_recursive_absolute(shots)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	skin = "forever"
	var error: String = client.connect_account(server, account, PASSWORD, false)
	if error != "":
		fail("Private account connection: " + error)
		return
	if not await enter_world():
		return
	var skin_error: String = client.preview_world_skin(true)
	if skin_error != "" or client.account_state().ui_skin != "Forever":
		fail("Forever skin unavailable: " + skin_error)
		return
	player = client.get_node("WorldUnits/" + character) as Node3D
	local_id = int(client.account_state().local_player_id)
	if not await wait_until(func(): return has_unit_mesh(), 60000, "Paladin body mesh"):
		return
	if not await wait_for_spell_setup(ready_path, continue_path):
		return
	client.set_world_minutes(720.0)
	client.set_camera_orbit(PI, -0.3, 12.0)
	if not await wait_until(func(): return client.spells_state().catalog_ready, 60000, "spell catalog"):
		return
	if not await wait_until(func(): return client.spells_state().known.has(CONSECRATION), 30000, "Consecration learned"):
		return
	await wait_frames(30)
	if shadowy_overlay_count(player) != 0 or non_target_shadowy_overlay_count() != 0:
		fail("Shadowy overlay was present before the cast")
		return
	await capture("shadowy-before")
	var sent_before: int = client.spells_state().sent.size()
	error = client.use_spell(CONSECRATION)
	if error != "":
		fail("Consecration request: " + error)
		return
	if not await wait_until(func(): return saw_caster_kit(), 10000, "Consecration SpellGo and caster kit"):
		return
	if client.spells_state().sent.size() != sent_before + 1:
		fail("Consecration did not send exactly one cast")
		return
	if not await wait_until(func(): return shadowy_overlay_count(player) > 0, 5000, "caster ShadowyEffect overlay"):
		return
	var caster_meshes := shadowy_overlay_count(player)
	var other_meshes := non_target_shadowy_overlay_count()
	if other_meshes != 0:
		fail("Shadowy overlay reached %d non-target meshes" % other_meshes)
		return
	await capture("shadowy-consecration")
	print("SHADOWY_CAST_PROOF skin=Forever character=", character,
		" local_id=", local_id, " spell=", CONSECRATION, " kit=", SHADOWY_KIT,
		" overlay_meshes=", caster_meshes, " non_target_overlays=", other_meshes)
	if not await wait_until(func(): return shadowy_overlay_count(player) == 0, 5000, "caster ShadowyEffect cleanup"):
		return
	if non_target_shadowy_overlay_count() != 0:
		fail("Shadowy overlay remained on a non-target mesh")
		return
	await capture("shadowy-expired")
	client.free()
	quit(0)

func wait_for_spell_setup(ready_path: String, continue_path: String) -> bool:
	if FileAccess.file_exists(ready_path) or FileAccess.file_exists(continue_path):
		fail("Spell setup barriers must be new files")
		return false
	var ready := FileAccess.open(ready_path, FileAccess.WRITE)
	if ready == null:
		fail("Could not create spell setup barrier: " + ready_path)
		return false
	ready.store_string("online " + character)
	ready.close()
	print("SHADOWY_SETUP_READY character=", character)
	return await wait_until(func(): return FileAccess.file_exists(continue_path), 120000, "admin spell setup")

func has_unit_mesh() -> bool:
	return player != null and not player.find_children("*", "MeshInstance3D", true, false).is_empty()

func shadowy_overlay_count(unit: Node) -> int:
	var count := 0
	for child in unit.find_children("*", "MeshInstance3D", true, false):
		var mesh := child as MeshInstance3D
		var overlay := mesh.material_overlay as ShaderMaterial
		if overlay != null and overlay.shader != null \
				and overlay.shader.resource_path == "res://shaders/shadowy_overlay.gdshader":
			count += 1
	return count

func non_target_shadowy_overlay_count() -> int:
	return shadowy_overlay_count(client) - shadowy_overlay_count(player)

func saw_caster_kit() -> bool:
	var visuals: Dictionary = client.spell_visuals_state()
	var saw_spell_go: bool = visuals.casts.any(func(c):
		return int(c.spell) == CONSECRATION and int(c.unit) == local_id and bool(c.go)
	)
	var saw_kit: bool = visuals.started.any(func(entry):
		return int(entry.spell) == CONSECRATION and int(entry.kit) == SHADOWY_KIT \
			and int(entry.unit) == local_id and str(entry.event) == "Cast"
	)
	return saw_spell_go and saw_kit
