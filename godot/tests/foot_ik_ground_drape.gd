extends SceneTree

# v4 proofs: foot IK on real Stormwind and Dazar'alor stairs, plus Death and Decay draping
# on flat ground, a raised surface edge, steps, and behind a wall. Offline: no server, real
# authored map, real player model, real spell kit.
#
# CAPTURE_CASE: footik | footik_pose_stability | footik_dazaralor | footik_stairs_sink
#   | drape_flat | drape_rug | drape_steps | drape_wall
#
# Headless frames run far faster than real time, so every wait is a wall-clock wait.

## CAPTURE_DIR writes the captures elsewhere than the landing evidence directory.
var out_dir := OS.get_environment("CAPTURE_DIR") if OS.get_environment("CAPTURE_DIR") != "" \
		else "/syncthing/AgentShared/2026-11-05/foot-ik-ground-drape/trigger/"
# Stormwind staircase: render treads from 107.95 down to 106.20 between x -8566 and -8562.
const STAIR_BOTTOM := Vector3(-8564.0, 107.4, -778.0)
const STAIR_TOP := Vector3(-8566.0, 0.0, -778.0)
# Open flat ground beside the city wall (collision floor equals the drawn ground).
const FLAT_GROUND := Vector3(-8590.0, 96.9, -770.0)
# Stormwind rug lying on a floor, at the stairs' foot.
const RUG := Vector3(-8550.4, 108.76, -720.9)
# The foot of the cliff under the ledge: seen from above the ledge, the wall hides the
# far half of the effect.
const WALL_FOOT := Vector3(-8559.0, 99.6, -770.0)
const DAZARALOR_FLAT := Vector3(-1116.61, 497.0734, -806.02)
const DAZARALOR_STAIR := Vector3(-1129.21, 500.2309, -806.02)
const DAZARALOR_REPORTED := Vector3(-1123.36, 498.18, -806.75)
const MAX_TARGET_DELTA := 1.6
const MAX_ROOT_OFFSET := 0.5
const MAX_STAIR_SOLE_GAP_YARDS := 0.01
const MAX_STAIR_SOLE_GAP_PIXELS := 1.0
const MAX_SOLE_PENETRATION_YARDS := 0.001
const MIN_STAIR_FOOT_NORMAL_DOT := 0.999
const MIN_SOLE_SKIN_WEIGHT := 0.25
const SOLE_REGION_FRACTION := 0.25
const MAX_STAIR_TORSO_DELTA_YARDS := 0.05
const MAX_STAIR_LEG_DELTA_BEYOND_TREAD_SPAN_YARDS := 0.02

const DECAY_VISUAL := 173378
const DECAY_KIT := 230208
const DECAY_SPELL := 43265

# CAPTURE_POINT=x,y,z moves the trigger captures to another open spot (default FLAT_GROUND).
func capture_point() -> Vector3:
	var text := OS.get_environment("CAPTURE_POINT")
	if text == "":
		return FLAT_GROUND
	var parts: PackedStringArray = text.split(",")
	return Vector3(parts[0].to_float(), parts[1].to_float(), parts[2].to_float())

var client: Node3D
var camera: Camera3D
var closed := false

func _initialize() -> void:
	call_deferred("run")

func run() -> void:
	var case := OS.get_environment("CAPTURE_CASE")
	if case == "":
		fail("CAPTURE_CASE is required")
		return
	root.size = Vector2i(1280, 720)
	DirAccess.make_dir_recursive_absolute(out_dir)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	await wait_ms(1500)
	var skin_error: String = client.preview_world_skin(true)
	if skin_error != "" or client.account_state().ui_skin != "Forever":
		fail("Forever skin unavailable: " + skin_error)
		return
	if case == "footik":
		await capture_foot_ik()
	elif case == "footik_pose_stability":
		await test_foot_ik_pose_stability()
	elif case == "footik_dazaralor":
		await test_dazaralor_stair_surface_reacquisition()
	elif case == "footik_stairs_sink":
		await capture_dazaralor_stair_sink()
	elif case == "drape_flat":
		await capture_drape("flat", FLAT_GROUND)
	elif case == "drape_rug":
		await capture_drape("rug", RUG)
	elif case == "drape_steps":
		await capture_drape("steps", STAIR_BOTTOM)
	elif case == "drape_wall":
		await capture_drape("wall", WALL_FOOT)
	elif case == "drape_trigger":
		await capture_trigger(DECAY_SPELL, "decay", [[0, "0.5"], [2500, "3"], [5500, "6"], [8500, "9"]])
	elif case == "drape_consecration":
		await capture_trigger(26573, "consecration", [[1000, "1"]])
	elif case == "drape_flamestrike":
		await capture_trigger(2120, "flamestrike", [[1000, "1"]])
	elif case == "drape_life":
		await capture_life()
	elif case == "footik_fps":
		await capture_fps()
	elif case == "dnd_fps":
		await capture_dnd_fps()
	elif case == "probe_grid":
		await capture_probe_grid()
	else:
		fail("unknown CAPTURE_CASE " + case)

func wait_ms(ms: int) -> void:
	var deadline := Time.get_ticks_msec() + ms
	while Time.get_ticks_msec() < deadline:
		await process_frame

func wait_until(condition: Callable, label: String, timeout_ms: int) -> bool:
	var deadline := Time.get_ticks_msec() + timeout_ms
	while Time.get_ticks_msec() < deadline:
		await process_frame
		if condition.call():
			return true
	fail("timeout: " + label)
	return false

func load_world(point: Vector3, directory: String = "Azeroth") -> bool:
	client.preview_set_focus(point)
	var error: String = client.preview_world_map(directory, point)
	if error != "":
		fail("map " + directory + ": " + error)
		return false
	if not await wait_until(
		func():
			var state: Dictionary = client.account_state()
			return client.terrain_height_at(point.x, point.z) != null \
				and state.terrain.pending_count == 0,
		"terrain", 240000):
		return false
	# The tile's objects are queued after the terrain is parsed; an empty queue right
	# after the map loads is not a loaded world.
	var started := Time.get_ticks_msec()
	var next_report := started
	while Time.get_ticks_msec() < started + 240000:
		await process_frame
		if objects_idle() and spawned_objects() > 0:
			return true
		if Time.get_ticks_msec() >= next_report:
			next_report += 5000
			print("WORLD %s terrain_pending=%s" % [
				client.preview_objects_debug(),
				client.account_state().terrain.pending_count])
	fail("preview objects never finished loading")
	return false

func spawned_objects() -> int:
	var debug: Dictionary = JSON.parse_string(client.preview_objects_debug())
	return debug.spawned_wmos + debug.spawned_doodads

func objects_idle() -> bool:
	var debug: Dictionary = JSON.parse_string(client.preview_objects_debug())
	return debug.waiting_assets == 0 and debug.pending == 0 and debug.loading == 0 \
		and debug.waiting == 0

func wait_objects() -> bool:
	var started := Time.get_ticks_msec()
	while Time.get_ticks_msec() < started + 180000:
		await process_frame
		if objects_idle() and spawned_objects() > 0:
			return true
	fail("preview objects never finished loading")
	return false

# Waits for a collision floor and a visible render surface at least `lift` yards above
# it (the WMO treads and the rug spawn after the terrain does).
func wait_surface(x: float, z: float, near: float, lift: float) -> Dictionary:
	var deadline := Time.get_ticks_msec() + 180000
	var probe := {}
	var next_report := Time.get_ticks_msec()
	while Time.get_ticks_msec() < deadline:
		probe = ground_probe(x, z, near)
		if not probe.is_empty() and probe.surface >= probe.floor + lift:
			return probe
		if Time.get_ticks_msec() >= next_report:
			next_report += 5000
			print("SURFACE raw=%s probe=%s objects=%s" % [
				JSON.stringify(client.preview_probe_surface(x, z, near)),
				JSON.stringify(probe),
				client.preview_objects_debug()])
		await wait_ms(500)
	return {}

func ground_at(point: Vector3) -> Dictionary:
	return client.preview_probe_surface(point.x, point.z, point.y if point.y != 0.0 else 120.0)

func place_camera(eye: Vector3, focus: Vector3) -> void:
	if camera == null:
		camera = Camera3D.new()
		camera.far = 3000.0
		root.add_child(camera)
		camera.current = true
	camera.position = eye
	camera.look_at(focus)
	var error: String = client.preview_world_lighting(focus, eye)
	if error != "":
		fail("lighting: " + error)

func capture(name: String, with_ui: bool) -> Image:
	# Offline, the client shows its out-of-world screen, which covers the whole viewport;
	# keep captures scene-only and rely on the asserted ui_skin for the Forever proof.
	if not with_ui:
		hide_ui(client)
	for frame in 3:
		await process_frame
	await RenderingServer.frame_post_draw
	var image := root.get_texture().get_image()
	if image == null or image.is_empty():
		fail("capture " + name + " produced no image")
		return null
	var path := out_dir.path_join(name + ".png")
	var error := image.save_png(path)
	if error != OK:
		fail("cannot save " + path)
		return null
	print("VIEWPORT size=%s image=%dx%d scaling_3d_mode=%d scale=%.3f msaa=%d anisotropy=%d" % [
		root.size, image.get_width(), image.get_height(), root.scaling_3d_mode,
		root.scaling_3d_scale, root.msaa_3d, root.anisotropic_filtering_level])
	print("CAPTURE skin=%s case=%s ui=%s file=%s" % [client.account_state().ui_skin,
		OS.get_environment("CAPTURE_CASE"), with_ui, path])
	return image

# Pixels that differ between two captures, with their bounding box.
func image_diff(before: Image, after: Image, threshold: float) -> Dictionary:
	var count := 0
	var low := Vector2i(before.get_width(), before.get_height())
	var high := Vector2i(-1, -1)
	for y in before.get_height():
		for x in before.get_width():
			var a := before.get_pixel(x, y)
			var b := after.get_pixel(x, y)
			if abs(a.r - b.r) + abs(a.g - b.g) + abs(a.b - b.b) > threshold:
				count += 1
				low = Vector2i(mini(low.x, x), mini(low.y, y))
				high = Vector2i(maxi(high.x, x), maxi(high.y, y))
	return {"count": count, "min": low, "max": high}

func spawn_decay(point: Vector3) -> bool:
	var started := Time.get_ticks_msec()
	var error := ""
	while Time.get_ticks_msec() < started + 120000:
		await process_frame
		error = client.preview_spell_kit(DECAY_VISUAL, DECAY_KIT, DECAY_SPELL, point)
		if error == "":
			return true
	fail("spell kit: " + error)
	return false

# Foot-to-tread gap (solved foot minus its target, 0 = on the tread) and knee angles.
func print_stance(tag: String) -> void:
	var entry: Dictionary = client.preview_foot_ik_state().characters[0]
	print("%s root_offset=%.3f gaps=%.3f,%.3f knees_deg=%.1f,%.1f animated_deg=%.1f,%.1f" % [tag,
		entry.root_offset,
		entry.solved[0] - entry.targets[0],
		entry.solved[1] - entry.targets[1],
		rad_to_deg(entry.knee_bend[0]),
		rad_to_deg(entry.knee_bend[1]),
		rad_to_deg(entry.knee_rest[0]),
		rad_to_deg(entry.knee_rest[1])])

# Side-on, waist-height, 4.5 yd from the legs, framing the feet and two treads.
func stair_camera(feet: Vector3) -> void:
	place_camera(feet + Vector3(0.0, 1.0, 4.5), feet + Vector3(0.0, 0.45, 0.0))

func test_dazaralor_stair_surface_reacquisition() -> void:
	if not await load_world(DAZARALOR_STAIR, "Zandalar"):
		return
	client.preview_set_focus(DAZARALOR_STAIR)
	if not await wait_objects():
		return
	var support: Dictionary = client.preview_probe_surface(
		DAZARALOR_STAIR.x, DAZARALOR_STAIR.z, DAZARALOR_STAIR.y)
	print("DAZARALOR-SUPPORT placement=%d group=%d" % [
		int(support.get("support_wmo_placement", -1)),
		int(support.get("support_wmo_group", -1))])
	if int(support.get("support_wmo_placement", -1)) != 18137051 \
		or int(support.get("support_wmo_group", -1)) != 21:
		fail("captured position is not supported by WMO 18137051 group 21")
		return
	var flat: Dictionary = await wait_surface(
		DAZARALOR_FLAT.x, DAZARALOR_FLAT.z, DAZARALOR_FLAT.y, 0.0)
	if flat.is_empty():
		fail("nearby flat surface did not load")
		return
	var error: String = client.preview_character(
		31, 2, 0, Vector3(DAZARALOR_FLAT.x, flat.floor, DAZARALOR_FLAT.z), PI)
	if error != "":
		fail("Zandalari male model: " + error)
		return
	client.preview_character_clip(0, 0, 0.0)
	client.preview_pause_character(0, true)
	client.preview_foot_ik_enabled(true)
	await wait_ms(500)
	var flat_state: Dictionary = client.preview_foot_ik_state().characters[0]
	if not assert_safe_foot_state(flat_state, "flat seed"):
		return
	client.preview_move_character(0, DAZARALOR_STAIR, PI)
	await process_frame
	var first_stair_state: Dictionary = client.preview_foot_ik_state().characters[0]
	if not assert_safe_foot_state(first_stair_state, "first stair frame"):
		return
	await wait_ms(600)
	var stair_state: Dictionary = client.preview_foot_ik_state().characters[0]
	if not assert_safe_foot_state(stair_state, "stair after settling"):
		return
	finish()

func capture_dazaralor_stair_sink() -> void:
	if not await load_world(DAZARALOR_REPORTED, "Zandalar"):
		return
	if not await wait_objects():
		return
	var reported_support: Dictionary = client.preview_probe_surface(
		DAZARALOR_REPORTED.x, DAZARALOR_REPORTED.z, DAZARALOR_REPORTED.y + 0.5)
	print("REPORTED-POSE-SUPPORT %s" % str(reported_support))
	if str(reported_support.get("support_source", "")) != "wmo":
		fail("reported stair position is not supported by WMO collision")
		return
	var stair := find_nearby_dazaralor_tread()
	if stair.is_empty():
		print("STAIR-SEARCH no nearby rendered sample; use the reported position")
		stair = {"position": DAZARALOR_REPORTED, "probe": reported_support}
	var stair_position: Vector3 = stair.position
	print("STAIR-POSE reported=%s selected=%s probe=%s" % [
		DAZARALOR_REPORTED, stair_position, str(stair.probe)])
	var error: String = client.preview_character(31, 2, 0, stair_position, PI)
	if error != "":
		fail("Zandalari male model: " + error)
		return
	client.preview_character_clip(0, 0, 0.0)
	client.preview_pause_character(0, true)
	client.preview_foot_ik_enabled(true)
	await wait_ms(1500)
	var state: Dictionary = client.preview_foot_ik_state().characters[0]
	if not state.has_rig:
		fail("FDID 1630447 has no detected leg rig")
		return
	var back_metrics: Dictionary = await capture_dazaralor_view(
		"stairs-back", stair_position, Vector3(0.0, 1.8, -4.2))
	var front_metrics: Dictionary = await capture_dazaralor_view(
		"stairs-front", stair_position, Vector3(0.0, 1.8, 4.2))
	var side_metrics: Dictionary = await capture_dazaralor_view(
		"stairs-side", stair_position, Vector3(4.2, 1.8, 0.0))
	var flat: Dictionary = await wait_surface(
		DAZARALOR_FLAT.x, DAZARALOR_FLAT.z, DAZARALOR_FLAT.y, 0.0)
	if flat.is_empty():
		fail("nearby flat control has no visible surface")
		return
	if int(flat.get("support_wmo_placement", -1)) != 18137051:
		fail("flat control is not supported by WMO 18137051: " + str(flat))
		return
	var flat_position := Vector3(DAZARALOR_FLAT.x, float(flat.surface), DAZARALOR_FLAT.z)
	client.preview_move_character(0, flat_position, PI)
	await wait_ms(1200)
	var flat_metrics: Dictionary = await capture_dazaralor_view(
		"flat-control", flat_position, Vector3(0.0, 1.8, -4.2))
	if not assert_stair_pose_matches_flat(back_metrics, flat_metrics, "back"):
		return
	if not assert_stair_pose_matches_flat(front_metrics, flat_metrics, "front"):
		return
	if not assert_stair_pose_matches_flat(side_metrics, flat_metrics, "side"):
		return
	finish()

func find_nearby_dazaralor_tread() -> Dictionary:
	var best := {}
	var best_distance := INF
	var probe_y := DAZARALOR_REPORTED.y + 0.5
	for x_step in range(-5, 6):
		for z_step in range(-5, 6):
			var x := DAZARALOR_REPORTED.x + float(x_step) * 0.2
			var z := DAZARALOR_REPORTED.z + float(z_step) * 0.2
			var probe: Dictionary = client.preview_probe_surface(x, z, probe_y)
			if int(probe.get("support_wmo_placement", -1)) != 18137051 \
				or is_nan(float(probe.get("surface", NAN))):
				continue
			var distance := Vector2(x - DAZARALOR_REPORTED.x,
				z - DAZARALOR_REPORTED.z).length_squared()
			if distance < best_distance:
				best_distance = distance
				best = {"position": Vector3(x, DAZARALOR_REPORTED.y, z), "probe": probe}
	return best

func capture_dazaralor_view(
	name: String, actor_position: Vector3, camera_offset: Vector3
) -> Dictionary:
	place_camera(actor_position + camera_offset, actor_position + Vector3(0.0, 0.95, 0.0))
	await wait_ms(300)
	var measurements := measure_dazaralor_stance(name)
	await capture(name, false)
	return measurements

func measure_dazaralor_stance(label: String) -> Dictionary:
	var state: Dictionary = client.preview_foot_ik_state().characters[0]
	print("FOOT-IK-STATE %s %s" % [label, str(state)])
	var actor := client.find_child("PreviewCharacter0", true, false) as Node3D
	var skeleton := actor.find_child("Skeleton3D", true, false) as Skeleton3D if actor != null else null
	if skeleton == null:
		fail(label + ": preview skeleton is missing")
		return {}
	var pelvis_bone := int(state.pelvis_bone)
	var head_bone := int(state.get("head_bone", -1))
	if head_bone < 0:
		fail(label + ": Zandalari model has no M2 Head key bone")
		return {}
	var pelvis := world_bone_position(skeleton, pelvis_bone, false)
	var head := world_bone_position(skeleton, head_bone, false)
	var pelvis_rest := world_bone_position(skeleton, pelvis_bone, true)
	var head_rest := world_bone_position(skeleton, head_bone, true)
	var pelvis_local := skeleton.get_bone_global_pose(pelvis_bone).origin
	var head_local := skeleton.get_bone_global_pose(head_bone).origin
	var pelvis_rest_local := skeleton.get_bone_global_rest(pelvis_bone).origin
	var head_rest_local := skeleton.get_bone_global_rest(head_bone).origin
	var head_ancestors := bone_ancestors(skeleton, head_bone)
	var torso_length := pelvis.distance_to(head)
	var torso_bind_length := pelvis_rest.distance_to(head_rest)
	var feet: Array[Dictionary] = []
	var model_scale := skeleton.global_transform.basis.get_scale().y
	for index in 2:
		var end_bone := int(state.foot_bones[index])
		var sole_bone := int(state.sole_bones[index])
		var foot := world_bone_position(skeleton, end_bone, false)
		var foot_rest := world_bone_position(skeleton, end_bone, true)
		var sample: Vector3 = state.ground_samples[index]
		var sample_normal: Vector3 = state.ground_normals[index]
		if sole_bone < 0:
			fail("%s foot %d has no skin-weighted sole bone" % [label, index])
			return {}
		var sole_basis := (skeleton.global_transform.basis \
			* skeleton.get_bone_global_pose(sole_bone).basis).orthonormalized()
		var foot_normal_dot := NAN
		if not is_nan(sample_normal.x) and not is_nan(sample_normal.y) and not is_nan(sample_normal.z):
			foot_normal_dot = sole_basis.y.normalized().dot(sample_normal.normalized())
		var offset := float(state.sole_heights[index]) * model_scale
		var surface_y := sample.y - offset if not is_nan(sample.y) else NAN
		var sole_contact := measure_skinned_sole_regions(
			actor, skeleton, sole_bone, sample, surface_y)
		if sole_contact.is_empty():
			fail("%s foot %d has no skinned heel/toe vertices" % [label, index])
			return {}
		var measurement := {
			"pelvis_to_foot_yards": pelvis.distance_to(foot),
			"pelvis_to_foot_bind_yards": pelvis_rest.distance_to(foot_rest),
			"sampled_surface_y": surface_y,
			"end_pivot_gap_yards": foot.y - sample.y if not is_nan(sample.y) else NAN,
			"foot_normal_dot": foot_normal_dot,
			"heel": sole_contact.heel,
			"toe": sole_contact.toe,
		}
		feet.append(measurement)
		print("SOLE-SENSOR %s foot=%d end=%d weighted_bone=%d surface_y=%.4f " % [
			label, index, end_bone, sole_bone, surface_y],
			"heel_gap=%.4fyd/%.2fpx toe_gap=%.4fyd/%.2fpx normal_dot=%.4f" % [
			float(measurement.heel.gap_yards), float(measurement.heel.gap_pixels),
			float(measurement.toe.gap_yards), float(measurement.toe.gap_pixels),
			foot_normal_dot])
	print("BODY-SENSOR %s pelvis=%d parent=%d head=%d parent=%d pelvis_is_head_ancestor=%s pelvis_local_y=%.3f/%.3f head_local_y=%.3f/%.3f pelvis_to_head=%.3f bind=%.3f delta=%.3f root_offset=%.3f" % [
		label, pelvis_bone, skeleton.get_bone_parent(pelvis_bone), head_bone,
		skeleton.get_bone_parent(head_bone), head_ancestors.has(pelvis_bone),
		pelvis_local.y, pelvis_rest_local.y, head_local.y, head_rest_local.y,
		torso_length, torso_bind_length, torso_length - torso_bind_length,
		float(state.root_offset)])
	return {
		"pelvis_to_head_yards": torso_length,
		"pelvis_to_head_bind_yards": torso_bind_length,
		"feet": feet,
	}

func measure_skinned_sole_regions(
	actor: Node3D, skeleton: Skeleton3D, sole_bone: int, sample: Vector3, surface_y: float
) -> Dictionary:
	if sole_bone < 0 or is_nan(sample.y) or is_nan(surface_y):
		return {}
	var points := collect_skinned_sole_vertices(actor, skeleton, sole_bone, sample)
	if points.is_empty():
		return {}
	var min_x := INF
	var max_x := -INF
	for point in points:
		var local: Vector3 = point.local
		min_x = minf(min_x, local.x)
		max_x = maxf(max_x, local.x)
	var span_x := max_x - min_x
	if span_x <= 0.0:
		return {}
	var heel := lowest_sole_vertex(
		points, min_x, min_x + span_x * SOLE_REGION_FRACTION, surface_y)
	var toe := lowest_sole_vertex(
		points, max_x - span_x * SOLE_REGION_FRACTION, max_x, surface_y)
	if heel.is_empty() or toe.is_empty():
		return {}
	return {"heel": heel, "toe": toe}

func collect_skinned_sole_vertices(
	actor: Node3D, skeleton: Skeleton3D, sole_bone: int, sample: Vector3
) -> Array[Dictionary]:
	var subtree := PackedByteArray()
	subtree.resize(skeleton.get_bone_count())
	for candidate in skeleton.get_bone_count():
		var ancestor := candidate
		while ancestor >= 0:
			if ancestor == sole_bone:
				subtree[candidate] = 1
				break
			ancestor = skeleton.get_bone_parent(ancestor)
	var sole_from_skeleton := skeleton.get_bone_global_pose(sole_bone).affine_inverse()
	var world_from_skeleton := skeleton.global_transform
	var vertices_out: Array[Dictionary] = []
	for mesh_node in actor.find_children("*", "MeshInstance3D", true, false):
		var instance := mesh_node as MeshInstance3D
		if not instance.is_visible_in_tree() or instance.get_node_or_null(instance.get_skeleton_path()) != skeleton:
			continue
		var mesh_resource := instance.mesh
		var skin := instance.skin
		if mesh_resource == null or skin == null:
			continue
		var palette: Array[Transform3D] = []
		for bind in skin.get_bind_count():
			var bone := skin.get_bind_bone(bind)
			palette.append(skeleton.get_bone_global_pose(bone) * skin.get_bind_pose(bind))
		for surface_index in mesh_resource.get_surface_count():
			var arrays: Array = mesh_resource.surface_get_arrays(surface_index)
			var vertices: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
			var bones: PackedInt32Array = arrays[Mesh.ARRAY_BONES]
			var weights: PackedFloat32Array = arrays[Mesh.ARRAY_WEIGHTS]
			if vertices.is_empty() or bones.is_empty() or weights.is_empty():
				continue
			var slots := bones.size() / vertices.size()
			for vertex_index in vertices.size():
				var skinned := Vector3.ZERO
				var sole_weight := 0.0
				for slot in slots:
					var influence := vertex_index * slots + slot
					var weight := weights[influence]
					var bind_index := bones[influence]
					if weight <= 0.0 or bind_index < 0 or bind_index >= palette.size():
						continue
					var bone := skin.get_bind_bone(bind_index)
					skinned += (palette[bind_index] * vertices[vertex_index]) * weight
					if bone >= 0 and bone < subtree.size() and subtree[bone] != 0:
						sole_weight += weight
				if sole_weight < MIN_SOLE_SKIN_WEIGHT:
					continue
				var sole_local := sole_from_skeleton * skinned
				if absf(sole_local.x) > 0.75 or absf(sole_local.y) > 0.5 or absf(sole_local.z) > 0.65:
					continue
				var world := world_from_skeleton * skinned
				if Vector2(world.x - sample.x, world.z - sample.z).length() > 0.85:
					continue
				vertices_out.append({"world": world, "local": sole_local})
	return vertices_out

func lowest_sole_vertex(
	points: Array[Dictionary], min_x: float, max_x: float, surface_y: float
) -> Dictionary:
	var lowest: Dictionary = {}
	for point in points:
		var local: Vector3 = point.local
		var world: Vector3 = point.world
		if local.x < min_x or local.x > max_x:
			continue
		if lowest.is_empty() or world.y < float(lowest.world.y):
			lowest = point
	if lowest.is_empty():
		return {}
	var position: Vector3 = lowest.world
	var gap_yards := position.y - surface_y
	var ground_pixel := camera.unproject_position(Vector3(position.x, surface_y, position.z)) if camera != null else Vector2(NAN, NAN)
	var sole_pixel := camera.unproject_position(position) if camera != null else Vector2(NAN, NAN)
	return {
		"position": position,
		"local_position": lowest.local,
		"gap_yards": gap_yards,
		"gap_pixels": absf(sole_pixel.y - ground_pixel.y),
	}

func assert_stair_pose_matches_flat(
	stair: Dictionary, flat: Dictionary, view: String
) -> bool:
	var torso_delta := absf(
		float(stair.pelvis_to_head_yards) - float(flat.pelvis_to_head_yards))
	var torso_bind_delta := absf(
		float(stair.pelvis_to_head_yards) - float(stair.pelvis_to_head_bind_yards))
	if is_nan(torso_delta) or is_nan(torso_bind_delta) \
		or torso_delta > MAX_STAIR_TORSO_DELTA_YARDS \
		or torso_bind_delta > MAX_STAIR_TORSO_DELTA_YARDS:
		fail("%s stair torso differs from flat or bind pose: %.3f/%.3f yd" % [
			view, torso_delta, torso_bind_delta])
		return false
	var tread_span := absf(
		float(stair.feet[0].sampled_surface_y) - float(stair.feet[1].sampled_surface_y))
	if is_nan(tread_span):
		fail("%s stair has no complete pair of tread samples" % view)
		return false
	var max_leg_delta := tread_span + MAX_STAIR_LEG_DELTA_BEYOND_TREAD_SPAN_YARDS
	for index in 2:
		var foot: Dictionary = stair.feet[index]
		for region_name in ["heel", "toe"]:
			var region: Dictionary = foot[region_name]
			var gap_yards := float(region.gap_yards)
			var gap_pixels := float(region.gap_pixels)
			if is_nan(gap_yards) or gap_yards < -MAX_SOLE_PENETRATION_YARDS:
				fail("%s stair foot %d %s is below its tread by %.4f yd" % [
					view, index, region_name, gap_yards])
				return false
			if gap_yards > MAX_STAIR_SOLE_GAP_YARDS:
				fail("%s stair foot %d %s floats %.4f yd above its tread" % [
					view, index, region_name, gap_yards])
				return false
			if is_nan(gap_pixels) or gap_pixels > MAX_STAIR_SOLE_GAP_PIXELS:
				fail("%s stair foot %d %s is %.2f px from its tread" % [
					view, index, region_name, gap_pixels])
				return false
		var normal_dot := float(foot.foot_normal_dot)
		if is_nan(normal_dot) or normal_dot < MIN_STAIR_FOOT_NORMAL_DOT:
			fail("%s stair foot %d is not aligned with its tread normal (dot %.4f)" % [
				view, index, normal_dot])
			return false
		var leg_delta := absf(
			float(foot.pelvis_to_foot_yards) - float(flat.feet[index].pelvis_to_foot_yards))
		if is_nan(leg_delta) or leg_delta > max_leg_delta:
			fail("%s stair leg %d differs by %.3f yd (limit %.3f; tread span %.3f)" % [
				view, index, leg_delta, max_leg_delta, tread_span])
			return false
		print("STAIR-LEG %s foot=%d delta=%.3f limit=%.3f tread_span=%.3f" % [
			view, index, leg_delta, max_leg_delta, tread_span])
	print("STAIR-ACCEPT %s torso_delta=%.3f bind_delta=%.3f" % [
		view, torso_delta, torso_bind_delta])
	return true

func bone_ancestors(skeleton: Skeleton3D, bone: int) -> Array[int]:
	var ancestors: Array[int] = []
	var current := bone
	while current >= 0:
		ancestors.append(current)
		current = skeleton.get_bone_parent(current)
	return ancestors

func world_bone_position(skeleton: Skeleton3D, bone: int, bind_pose: bool) -> Vector3:
	var pose: Transform3D = skeleton.get_bone_global_rest(bone) if bind_pose \
		else skeleton.get_bone_global_pose(bone)
	return skeleton.global_transform * pose.origin

func assert_safe_foot_state(state: Dictionary, label: String) -> bool:
	if not state.has_rig:
		fail(label + ": FDID 1630447 has no detected leg rig")
		return false
	if maxf(state.weights[0], state.weights[1]) < 0.5:
		fail(label + ": no foot has a valid surface target: " + JSON.stringify(state))
		return false
	for index in 2:
		var delta := absf(float(state.targets[index]) - float(state.animated[index]))
		if delta > MAX_TARGET_DELTA + 0.01:
			fail(label + ": foot target is more than one step away: " + JSON.stringify(state))
			return false
	if absf(float(state.root_offset)) > MAX_ROOT_OFFSET + 0.01:
		fail(label + ": pelvis offset exceeds half a yard: " + JSON.stringify(state))
		return false
	print("FOOTIK-" + label + " " + JSON.stringify(state))
	return true

func capture_foot_ik() -> void:
	if not await load_world(STAIR_BOTTOM):
		return
	client.set_world_minutes(1440.0)
	client.preview_set_focus(STAIR_BOTTOM)
	if not await wait_objects():
		return
	await wait_ms(1200)
	var spot: Dictionary = await wait_surface(STAIR_BOTTOM.x, STAIR_BOTTOM.z, 120.0, 0.2)
	if spot.is_empty():
		fail("no stair surface at the capture point")
		return
	var tread: float = spot.surface
	var floor_y: float = spot.floor
	print("STAIR floor=%.2f surface=%.2f" % [floor_y, tread])
	# Face up the stairs (-x); the camera looks along +z, side-on to the stride.
	var error: String = client.preview_character(1, 2, 0, Vector3(STAIR_BOTTOM.x, floor_y, STAIR_BOTTOM.z), PI)
	if error != "":
		fail("character: " + error)
		return
	client.preview_character_clip(0, 0, 0.0)
	client.preview_pause_character(0, true)
	client.preview_foot_ik_enabled(false)
	await wait_ms(1500)
	# Calibrate: sink the authored feet a third of a yard under the tread so the
	# before frame shows the feet inside the step and the after frame on top of it.
	var stance: Dictionary = client.preview_foot_ik_state().characters[0]
	var feet: float = (stance.animated[0] + stance.animated[1]) * 0.5
	var node_y: float = floor_y + (tread - 0.35) - feet
	client.preview_move_character(0, Vector3(STAIR_BOTTOM.x, node_y, STAIR_BOTTOM.z), PI)
	await wait_ms(1200)
	# Low and side-on to the run, just above tread height and far enough back to keep the
	# whole body in frame, so the tread edge and the riser stay visible.
	place_camera(Vector3(STAIR_BOTTOM.x, node_y + 0.40, STAIR_BOTTOM.z + 3.4),
		Vector3(STAIR_BOTTOM.x, node_y + 0.30, STAIR_BOTTOM.z))
	await wait_ms(400)
	print("PLACED node=%.2f tread=%.2f" % [node_y, tread])
	# The same framing without the character, to prove where the legs and treads are.
	client.preview_remove_characters()
	await wait_ms(400)
	await capture("foot-ik-stairs-empty", false)
	if closed:
		return
	error = client.preview_character(1, 2, 0, Vector3(STAIR_BOTTOM.x, floor_y, STAIR_BOTTOM.z), PI)
	if error != "":
		fail("character: " + error)
		return
	client.preview_character_clip(0, 0, 0.0)
	client.preview_pause_character(0, true)
	client.preview_foot_ik_enabled(false)
	client.preview_move_character(0, Vector3(STAIR_BOTTOM.x, node_y, STAIR_BOTTOM.z), PI)
	await wait_ms(1200)
	var feet_point := Vector3(STAIR_BOTTOM.x, node_y, STAIR_BOTTOM.z)
	print("FRAME feet=%s head=%s" % [camera.unproject_position(feet_point),
		camera.unproject_position(feet_point + Vector3(0.0, 1.9, 0.0))])
	print_stance("STAND-BEFORE")
	print("STAND-BEFORE " + JSON.stringify(client.preview_foot_ik_state()))
	var before_image: Image = await capture("foot-ik-stairs-stand-before", false)
	if closed:
		return
	client.preview_foot_ik_enabled(true)
	await wait_ms(1500)
	print_stance("STAND-AFTER")
	print("STAND-AFTER " + JSON.stringify(client.preview_foot_ik_state()))
	var after_image: Image = await capture("foot-ik-stairs-stand-after", false)
	if before_image != null and after_image != null:
		print("DIFF stand-before-vs-after %s" % JSON.stringify(
			image_diff(before_image, after_image, 0.09)))
	if closed:
		return
	# Walk up: three stride frames, each one tread higher, at successive positions.
	client.preview_foot_ik_enabled(true)
	client.preview_character_clip(0, 4, 0.0)
	client.preview_pause_character(0, false)
	for step in 3:
		var up := float(step)
		var at := Vector3(STAIR_BOTTOM.x - up, node_y + 0.43 * up, STAIR_BOTTOM.z)
		client.preview_move_character(0, at, PI)
		place_camera(Vector3(at.x, at.y + 0.75, at.z + 2.8), Vector3(at.x, at.y + 0.35, at.z))
		var lift := 0.0
		var deadline := Time.get_ticks_msec() + 5000
		while Time.get_ticks_msec() < deadline:
			await process_frame
			var entry: Dictionary = client.preview_foot_ik_state().characters[0]
			lift = abs(entry.animated[0] - entry.animated[1])
			if lift > 0.12:
				break
		client.preview_pause_character(0, true)
		print("WALK-%d lift=%.3f at=%s" % [step, lift, JSON.stringify(at)])
		print_stance("WALK-%d" % step)
		await wait_ms(500)
		await capture("foot-ik-stairs-walk-%d" % step, false)
		if closed:
			return
		client.preview_pause_character(0, false)
	finish()

func sample_local_rotations(skeleton: Skeleton3D) -> Array:
	var rotations: Array = []
	for index in skeleton.get_bone_count():
		rotations.append(skeleton.get_bone_pose_rotation(index))
	return rotations

func bone_deviations(sampled: Array, skeleton: Skeleton3D) -> PackedFloat32Array:
	var deviations := PackedFloat32Array()
	for index in mini(sampled.size(), skeleton.get_bone_count()):
		var from: Quaternion = sampled[index]
		var to: Quaternion = skeleton.get_bone_pose_rotation(index)
		var cosine := absf(from.normalized().dot(to.normalized()))
		deviations.append(rad_to_deg(2.0 * acos(clampf(cosine, 0.0, 1.0))))
	return deviations

func largest_deviation(deviations: PackedFloat32Array) -> Dictionary:
	var largest_index := -1
	var largest_degrees := 0.0
	for index in deviations.size():
		if deviations[index] > largest_degrees:
			largest_index = index
			largest_degrees = deviations[index]
	return {"index": largest_index, "degrees": largest_degrees}

func process_frames_for(milliseconds: int) -> int:
	var deadline := Time.get_ticks_msec() + milliseconds
	var frames := 0
	while Time.get_ticks_msec() < deadline:
		await process_frame
		frames += 1
	return frames

func select_static_dead_sequence(animation: Node) -> Dictionary:
	var initial: Dictionary = animation.call("animation_trace")
	for index in mini(int(initial.get("sequence_count", 0)), 32):
		if not animation.call("play_sequence", index, true):
			continue
		var deadline := Time.get_ticks_msec() + 500
		while Time.get_ticks_msec() < deadline:
			await process_frame
			var state: Dictionary = animation.call("animation_trace")
			if int(state.get("sequence", -1)) == 6 \
				and int(state.get("sequence_index", -1)) == index \
				and bool(state.get("sampling", false)) \
				and not bool(state.get("pose_varies", true)) \
				and not bool(state.get("pose_written_this_frame", true)):
				return {"index": index, "state": state}
	return {}

func test_foot_ik_pose_stability() -> void:
	if not await load_world(STAIR_BOTTOM):
		return
	client.preview_set_focus(STAIR_BOTTOM)
	if not await wait_objects():
		return
	var spot: Dictionary = await wait_surface(STAIR_BOTTOM.x, STAIR_BOTTOM.z, 120.0, 0.2)
	if spot.is_empty():
		fail("no stair surface at the static-pose capture point")
		return
	var floor_y: float = spot.floor
	var tread: float = spot.surface
	var error: String = client.preview_character(
		1, 2, 0, Vector3(STAIR_BOTTOM.x, floor_y, STAIR_BOTTOM.z), PI)
	if error != "":
		fail("character: " + error)
		return
	client.preview_foot_ik_enabled(false)
	var character: Node = client.get_node("PreviewCharacter0")
	var animation: Node = character.get_node("M2Animation")
	var static_sequence: Dictionary = await select_static_dead_sequence(animation)
	if static_sequence.is_empty():
		fail("the real human-male model has no sampled, non-varying Dead sequence")
		return
	var trace: Dictionary = animation.call("animation_trace")
	var writes: int = int(trace.pose_writes)
	for _frame in 8:
		await process_frame
		trace = animation.call("animation_trace")
		if trace.pose_varies or not trace.sampling or trace.pose_written_this_frame \
			or int(trace.pose_writes) != writes:
			fail("Dead sequence did not hold a sampled pose without animation writes: " \
				+ JSON.stringify(trace))
			return
	var state: Dictionary = client.preview_foot_ik_state().characters[0]
	if not state.has_rig:
		fail("the human-male test model has no foot rig")
		return
	var feet: float = (state.animated[0] + state.animated[1]) * 0.5
	var node_y: float = floor_y + (tread - 0.35) - feet
	client.preview_move_character(0, Vector3(STAIR_BOTTOM.x, node_y, STAIR_BOTTOM.z), PI)
	await process_frames_for(250)
	state = client.preview_foot_ik_state().characters[0]
	trace = animation.call("animation_trace")
	if trace.pose_varies or not trace.sampling or trace.pose_written_this_frame:
		fail("moving the preview changed the held animation state: " + JSON.stringify(trace))
		return
	var skeleton: Skeleton3D
	for candidate in character.find_children("*", "Skeleton3D", true, false):
		if candidate.get_bone_count() > 0:
			skeleton = candidate as Skeleton3D
			break
	if skeleton == null:
		fail("preview player model has no Skeleton3D")
		return
	var sampled: Array = sample_local_rotations(skeleton)
	client.preview_foot_ik_enabled(true)
	var first_frames: int = await process_frames_for(1500)
	var first: PackedFloat32Array = bone_deviations(sampled, skeleton)
	var first_state: Dictionary = client.preview_foot_ik_state().characters[0]
	trace = animation.call("animation_trace")
	if absf(first_state.root_offset) < 0.05 \
		or absf(first_state.targets[0] - first_state.targets[1]) < 0.1 \
		or maxf(first_state.weights[0], first_state.weights[1]) < 0.5 \
		or trace.pose_varies or not trace.sampling or trace.pose_written_this_frame:
		fail("stair IK did not reach the intended sampled dead pose: state=" \
			+ JSON.stringify(first_state) + " animation=" + JSON.stringify(trace))
		return
	var settled: Dictionary = largest_deviation(first)
	if settled.index < 0 or settled.degrees < 1.0:
		fail("stair IK did not change a leg rotation: " + JSON.stringify(settled))
		return
	var later_frames: int = await process_frames_for(1500)
	var later: PackedFloat32Array = bone_deviations(sampled, skeleton)
	var growth := 0.0
	var growth_index := -1
	for index in mini(first.size(), later.size()):
		var change := absf(later[index] - first[index])
		if change > growth:
			growth = change
			growth_index = index
	print("POSE-STABILITY sequence=%d index=%d frames=%d+%d max=%.2f->%.2f drift=%.2f bone=%s foot=%s" % [
		trace.sequence, static_sequence.index, first_frames, later_frames,
		settled.degrees, largest_deviation(later).degrees, growth,
		str(skeleton.get_bone_name(growth_index)) if growth_index >= 0 else "none",
		JSON.stringify(client.preview_foot_ik_state().characters[0])])
	if growth > 0.5:
		fail("post-IK local bone rotation drifted %.2f degrees on %s" % [
			growth, str(skeleton.get_bone_name(growth_index))])
		return
	finish()

# The collision floor and visible surface under a column, searched from a few heights
# above the terrain: an authored floor can sit anywhere above it.
func ground_probe(x: float, z: float, near: float) -> Dictionary:
	var terrain: float = client.terrain_height_at(x, z)
	var origins := [near, terrain + 10.0, terrain + 3.0, terrain + 1.5, terrain + 20.0, terrain + 30.0]
	for origin in origins:
		if origin == 0.0:
			continue
		var probe: Dictionary = client.preview_probe_surface(x, z, origin)
		if probe.floor == null or is_nan(probe.floor):
			continue
		if probe.surface == null or is_nan(probe.surface):
			continue
		return probe
	return {}

# Ten paired fixed-pose windows with foot IK off and on in one client: wall-clock and
# engine process milliseconds per frame, the cost the solve adds to a still frame.
func capture_fps() -> void:
	if not await load_world(STAIR_BOTTOM):
		return
	client.preview_set_focus(STAIR_BOTTOM)
	if not await wait_objects():
		return
	var spot: Dictionary = await wait_surface(STAIR_BOTTOM.x, STAIR_BOTTOM.z, 120.0, 0.2)
	if spot.is_empty():
		fail("no stair surface at the capture point")
		return
	var error: String = client.preview_character(1, 2, 0,
		Vector3(STAIR_BOTTOM.x, spot.floor, STAIR_BOTTOM.z), PI)
	if error != "":
		fail("character: " + error)
		return
	client.preview_character_clip(0, 0, 0.0)
	client.preview_pause_character(0, true)
	await wait_ms(1200)
	place_camera(Vector3(STAIR_BOTTOM.x, spot.floor + 0.75, STAIR_BOTTOM.z + 2.8),
		Vector3(STAIR_BOTTOM.x, spot.floor + 0.35, STAIR_BOTTOM.z))
	var off := []
	var on := []
	for round in 10:
		client.preview_foot_ik_enabled(false)
		await wait_ms(500)
		off.append(await sample_frames(120))
		client.preview_foot_ik_enabled(true)
		await wait_ms(500)
		on.append(await sample_frames(120))
	print("FPS off=%s" % JSON.stringify(off))
	print("FPS on=%s" % JSON.stringify(on))
	print("FPS state %s" % JSON.stringify(client.preview_foot_ik_state()))
	finish()

func sample_frames(count: int) -> Array:
	var started := Time.get_ticks_usec()
	var process := 0.0
	for index in count:
		await process_frame
		process += Performance.get_monitor(Performance.TIME_PROCESS) * 1000.0
	var wall_ms := float(Time.get_ticks_usec() - started) / float(count) / 1000.0
	return [wall_ms, process / float(count)]

# The M2 material clock, which drives the effect's global-sequence UV scroll.
func material_clock_ms() -> float:
	var clock := root.get_node_or_null("/root/M2MaterialClock")
	return float(clock.call("elapsed_time_ms")) if clock != null else 0.0

# Waits for the material clock to pass the next whole second and prints it.
func wait_material_second() -> void:
	var target := (floorf(material_clock_ms() / 1000.0) + 1.0) * 1000.0
	var deadline := Time.get_ticks_msec() + 15000
	while material_clock_ms() < target and Time.get_ticks_msec() < deadline:
		await process_frame
	print("MCLOCK %.0f" % material_clock_ms())

# The meshes the replayed area trigger spawned (its anchors are named AreaTrigger*).
func trigger_meshes() -> int:
	var count := 0
	for anchor in root.find_children("AreaTrigger*", "", true, false):
		count += anchor.find_children("*", "MeshInstance3D", true, false).size()
	return count

# The meshes the previewed kit has spawned under its anchors.
func kit_meshes() -> int:
	var count := 0
	for child in client.get_children():
		if str(child.name).begins_with("PreviewKit"):
			count += child.find_children("*", "MeshInstance3D", true, false).size()
	return count

# Spawns the kit and freezes it shortly after its meshes appear, so both captures show
# the same animation time and the effect has not expired yet.
func spawn_and_pause(point: Vector3) -> bool:
	if not await spawn_decay(point):
		return false
	var deadline := Time.get_ticks_msec() + 20000
	while Time.get_ticks_msec() < deadline:
		await process_frame
		if kit_meshes() > 0:
			await wait_ms(1200)
			pause_kits(true)
			await wait_ms(200)
			print("KIT-%s meshes=%d" % [OS.get_environment("CAPTURE_CASE"), kit_meshes()])
			return true
	fail("kit meshes never appeared")
	return false

func capture_drape(label: String, point: Vector3) -> void:
	if not await load_world(point):
		return
	client.preview_set_focus(point)
	if not await wait_objects():
		return
	await wait_ms(1500)
	var lift := 0.0
	if label == "steps":
		lift = 0.2
	elif label == "rug":
		lift = 0.01
	var probe: Dictionary = await wait_surface(point.x, point.z, point.y, lift)
	if probe.is_empty():
		fail("no collision floor and render surface at the capture point")
		return
	# Anchor the effect on the ground it is meant to lie on.
	point.y = probe.floor
	print("PROBE-%s %s" % [label, JSON.stringify(probe)])
	if label == "steps":
		# The ramp-to-tread gap along the flight, and across it, decides the rise window.
		for offset in range(-8, 9):
			var at := point + Vector3(0.5 * float(offset), 0.0, 0.0)
			var column: Dictionary = client.preview_probe_surface(at.x, at.z, point.y + 0.5)
			print("STEPCOLUMN x=%.1f floor=%.2f surface=%.2f" % [at.x,
				column.floor, column.surface])
	# 45 degrees above, close enough that the 17.7 yd disc fills the frame.
	if label == "wall":
		place_camera(Vector3(point.x - 7.5, point.y + 9.4, point.z + 1.0), point)
	else:
		place_camera(point + Vector3(3.6, 3.6, 4.8), point)
	# The kit's real scale: attach 0.75 x effect name 3.0 over a 7.85 yd quad.
	var half := 7.85 * 0.75 * 3.0 * 0.5
	print("DISC-%s center=%s corners=%s" % [label,
		camera.unproject_position(point),
		[camera.unproject_position(point + Vector3(-half, 0.0, -half)),
		camera.unproject_position(point + Vector3(half, 0.0, -half)),
		camera.unproject_position(point + Vector3(half, 0.0, half)),
		camera.unproject_position(point + Vector3(-half, 0.0, half))]])
	# No effect at all, to measure how much of the disc's footprint the effect covers.
	await capture("ground-drape-%s-none" % label, false)
	if closed:
		return
	# Before: draping off, the authored kit placement (a yard above its anchor). Both
	# captures freeze the kit at the same animation time, so only draping differs.
	client.preview_set_drape(false)
	if not await spawn_and_pause(point):
		return
	print("KIT-%s before %s" % [label, JSON.stringify(client.spell_visuals_state())])
	await capture("ground-drape-%s-before" % label, false)
	if closed:
		return
	client.preview_clear_kits()
	await wait_ms(400)
	# After: draping on, same kit at the same point.
	client.preview_set_drape(true)
	if not await spawn_and_pause(point):
		return
	print("KIT-%s after %s" % [label, JSON.stringify(client.spell_visuals_state())])
	await capture("ground-drape-%s-after" % label, false)
	if closed:
		return
	finish()

# Freezes every kit animation at the same time in both captures.
# The effect over its lifetime: which tracks we evaluate, sampled at 0, 0.5, 2 and 5 s.
func capture_life() -> void:
	var point := FLAT_GROUND
	if not await load_world(point):
		return
	client.preview_set_focus(point)
	if not await wait_objects():
		return
	await wait_ms(1500)
	var probe: Dictionary = await wait_surface(point.x, point.z, point.y, 0.0)
	if probe.is_empty():
		fail("no ground at the capture point")
		return
	point.y = probe.floor
	place_camera(point + Vector3(3.6, 3.6, 4.8), point)
	client.preview_set_drape(true)
	await capture("ground-drape-life-none", false)
	if not await spawn_decay(point):
		return
	var started := Time.get_ticks_msec()
	for at in [0, 500, 1500, 2000, 2500, 3000, 4000, 5000]:
		var wait: int = int(at) - int(Time.get_ticks_msec() - started)
		if wait > 0:
			await wait_ms(wait)
		print("LIFE t=%d materials=%s" % [at, JSON.stringify(client.preview_kit_materials())])
		await capture("ground-drape-life-%d" % at, false)
		if closed:
			return
	finish()

# The oblique eye the trigger captures use, or a straight-down one under
# CAPTURE_CAMERA=topdown: the same effect state seen face-on instead of at a grazing angle.
# CAPTURE_TOP_HEIGHT sets the height in yards (default 18, which frames the whole disc).
func trigger_eye(point: Vector3) -> Vector3:
	if OS.get_environment("CAPTURE_CAMERA") == "topdown":
		var height := OS.get_environment("CAPTURE_TOP_HEIGHT")
		return point + Vector3(0.001, height.to_float() if height != "" else 18.0, 0.0)
	return point + Vector3(3.6, 3.6, 4.8)

# Prints the collision floor, drawn surface and terrain height on a grid, to choose a
# ground spot for the trigger captures. CAPTURE_PROBE=centre_x,centre_z[,spacing,steps].
func capture_probe_grid() -> void:
	var spec := OS.get_environment("CAPTURE_PROBE")
	if spec == "":
		fail("CAPTURE_PROBE is required")
		return
	var parts: PackedStringArray = spec.split(",")
	var centre := Vector3(parts[0].to_float(), 96.9, parts[1].to_float())
	var spacing := parts[2].to_float() if parts.size() > 2 else 10.0
	var steps := parts[3].to_int() if parts.size() > 3 else 2
	if not await load_world(centre):
		return
	if not await wait_objects():
		return
	for row in range(-steps, steps + 1):
		for column in range(-steps, steps + 1):
			var x := centre.x + float(column) * spacing
			var z := centre.z + float(row) * spacing
			print("PROBEGRID %.1f %.1f %s" % [x, z,
				JSON.stringify(client.preview_probe_surface(x, z, centre.y))])
	finish()

# Ten fixed-pose windows of the drawn Death and Decay disc, for the filtering frame cost.
func capture_dnd_fps() -> void:
	var point := capture_point()
	if not await load_world(point):
		return
	client.preview_set_focus(point)
	if not await wait_objects():
		return
	await wait_ms(1200)
	place_camera(trigger_eye(point), point)
	var started := Time.get_ticks_msec()
	while Time.get_ticks_msec() < started + 60000:
		await process_frame
		client.preview_area_trigger(DECAY_SPELL, point, 8.0, 10.0, 0)
		if trigger_meshes() > 0:
			break
	if trigger_meshes() == 0:
		fail("dnd_fps: the kit never spawned")
		return
	await wait_ms(800)
	pause_kits(true)
	var windows := []
	for round in 10:
		windows.append(await sample_frames(120))
	print("FPS dnd meshes=%d %s" % [trigger_meshes(), JSON.stringify(windows)])
	finish()

# Area-trigger ground visuals: replay the trigger's kits like a server update does and
# capture the effect while it is up.
func capture_trigger(spell: int, prefix: String, shots: Array) -> void:
	var point := capture_point()
	var tag := prefix
	if OS.get_environment("CAPTURE_CAMERA") == "topdown":
		tag = prefix + "-topdown"
	if not await load_world(point):
		return
	client.preview_set_focus(point)
	if not await wait_objects():
		return
	# Anchor the effect on the ground it lies on, at whatever spot CAPTURE_POINT names: the
	# visible surface when the point is on a drawn floor, else the collision floor.
	var raw: Dictionary = client.preview_probe_surface(point.x, point.z, point.y)
	if raw.is_empty():
		fail("no collision floor at the capture point")
		return
	point.y = raw.surface if raw.get("surface") != null else raw.floor
	print("PROBE-%s %s" % [tag, JSON.stringify(raw)])
	await wait_ms(1200)
	place_camera(trigger_eye(point), point)
	await capture("area-trigger-%s-none" % tag, false)
	# Control: the same kit through the preview path that was visible in v5, to separate a
	# replay bug from a fixture/camera problem.
	if prefix == "decay":
		# `preview_spell_kit` answers "preparing" until the kit's assets are in; retry like
		# the v5 drape cases did, then wait for the models to spawn.
		var started_kit := Time.get_ticks_msec()
		while Time.get_ticks_msec() < started_kit + 60000:
			await process_frame
			if client.preview_spell_kit(DECAY_VISUAL, DECAY_KIT, DECAY_SPELL, point) == "":
				break
		var spawned := Time.get_ticks_msec()
		while kit_meshes() == 0 and Time.get_ticks_msec() < spawned + 60000:
			await process_frame
		print("area trigger control: meshes=%d" % kit_meshes())
		await wait_ms(1200)
		pause_kits(true)
		await capture("area-trigger-%s-preview-kit" % tag, false)
		client.preview_clear_kits()
		await wait_ms(300)
		await capture("area-trigger-%s-none2" % tag, false)
	var started := Time.get_ticks_msec()
	var pulse := 0
	for shot in shots:
		var at: int = shot[0]
		var wait: int = at - int(Time.get_ticks_msec() - started)
		if wait > 0:
			await wait_ms(wait)
		client.preview_area_trigger(spell, point, 8.0, 10.0, pulse)
		pulse += 1
		# The one-shot fades in over its first 600 ms; capture at its steady frame.
		await wait_ms(800)
		# The kit's material clock keeps running while the animation is paused, so wait for
		# it to reach a whole second: two runs then capture the same UV scroll.
		await wait_material_second()
		# A/B: CAPTURE_HIDE lists batch names to hide (e.g. "Batch1,Batch2").
		var hide := OS.get_environment("CAPTURE_HIDE")
		if hide != "":
			for name in hide.split(","):
				client.preview_hide_batches(name.strip_edges(), true)
		if OS.get_environment("CAPTURE_BLOB") != "":
			client.preview_area_trigger_blob(true)
		if OS.get_environment("CAPTURE_MATERIALS") != "":
			print("MATERIALS-%s %s" % [shot[1], JSON.stringify(client.preview_kit_materials())])
		var extent := effect_extent()
		print("EXTENT-%s-%s %s" % [tag, shot[1], JSON.stringify(extent)])
		print("NODES-%s-%s %s" % [tag, shot[1], JSON.stringify(trigger_node_kinds())])
		print("PARTICLES-%s-%s %s" % [tag, shot[1], JSON.stringify(particle_nodes())])
		print("KITCLOCK-%s-%s %s" % [tag, shot[1], JSON.stringify(client.spell_visuals_state().clock)])
		await capture("area-trigger-%s-%s" % [tag, shot[1]], false)
		if closed:
			return
	finish()

# Particle nodes in the client, with their instance counts: proves whether the kit's
# emitter model drew anything.
func particle_nodes() -> Dictionary:
	var found := {}
	for node in client.find_children("*", "MultiMeshInstance3D", true, false):
		var pool := node as MultiMeshInstance3D
		found[str(pool.name)] = [pool.multimesh.instance_count if pool.multimesh else 0,
			pool.visible]
	return found

# Node classes the replayed area trigger holds: proves which of the kit's models drew.
func trigger_node_kinds() -> Dictionary:
	var kinds := {}
	for anchor in root.find_children("AreaTrigger*", "", true, false):
		for node in anchor.find_children("*", "", true, false):
			var kind := node.get_class()
			kinds[kind] = int(kinds.get(kind, 0)) + 1
	return kinds

# World-space bounds of every mesh a replayed area trigger drew, in yards.
func effect_extent() -> Dictionary:
	var lo := Vector3(INF, INF, INF)
	var hi := -lo
	for anchor in root.find_children("AreaTrigger*", "", true, false):
		for mesh in anchor.find_children("*", "MeshInstance3D", true, false):
			var box: AABB = (mesh as MeshInstance3D).get_aabb()
			var placed: Transform3D = (mesh as MeshInstance3D).get_global_transform()
			for corner in 8:
				var point := placed * box.get_endpoint(corner)
				lo = lo.min(point)
				hi = hi.max(point)
	return {"min": [lo.x, lo.y, lo.z], "max": [hi.x, hi.y, hi.z],
		"x": hi.x - lo.x, "z": hi.z - lo.z}

func pause_kits(paused: bool) -> void:
	for child in client.get_children():
		if not str(child.name).begins_with("PreviewKit"):
			continue
		for player in child.find_children("*", "WowAnimationPlayer", true, false):
			player.call("set_paused", paused)

func hide_ui(node: Node) -> void:
	for child in node.get_children():
		if child is CanvasLayer:
			child.visible = false
		elif child is Control:
			child.hide()
		else:
			hide_ui(child)

func finish() -> void:
	if closed:
		return
	closed = true
	if is_instance_valid(client):
		client.free()
	print("PASS: " + OS.get_environment("CAPTURE_CASE"))
	quit(0)

func fail(error: String) -> void:
	if closed:
		return
	closed = true
	push_error(error)
	if is_instance_valid(client):
		client.free()
	quit(1)
