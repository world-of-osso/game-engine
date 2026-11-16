extends SceneTree

## Tree-felling prototype capture (client-only, no server): loads Elwynn offline, fells one
## real ADT-placed tree with `world/fell_animation.gd` and saves one PNG per 1/30 s step
## for each camera. Run with `--fixed-fps 30` so every process step is exactly 1/30 s.
##
## TREE_FELLING_OUT    frame root; frames go to <out>/<view>/frame_NNNN.png (required)
## TREE_FELLING_VIEWS  comma list of "third[:orbit degrees]" and "close[:side]" (see
##                     frame_view); the shared videos use "third:115,close:-1"
## TREE_FELLING_PROBE  "1": log the scene and save one still per view (also "overview"), no felling
## TREE_FELLING_SIZE   viewport "WxH" (default 1920x1080)

const FellAnimation := preload("res://world/fell_animation.gd")

const MAP := "azeroth"
## Elwynn Forest near Eastvale Logging Camp, azeroth MDDF uniqueId 20934: elwynntreemid01.m2
## (FDID 189932, 12.2 yd tall unscaled), scale 1.196, WoW (-9659.79, -1511.70, 57.23) on an
## 11 degree slope (azeroth_34_50_obj0.adt, FDID 778438) with four more elwynntreemid01 within
## 25 yd and no WMO within 35 yd. Engine axes are (X, Z, -Y).
const TREE_UID := 20934
const TREE_POINT := Vector3(-9659.79, 57.23, 1511.70)
## world/azeroth/elwynn/passivedoodads/trees/stumps/elwynntreestump01.m2: authored for the
## giant canopy oaks, its top is 1.15 yd in radius, so it is scaled to this trunk's 0.5 yd.
const STUMP_FDID := 189939
const STUMP_TOP_RADIUS := 1.15
## world/generic/human/passive doodads/firewood/firewoodpile03.m2 (0.9 yd tall, 1.6 yd wide).
const LOGS_FDID := 198198
## Harvesting Timber (spell 269331), SpellVisual 70228: kit 97409 per swing places
## spells/splintering_wood.m2 (FDID 517176) after its 1.0 s StartDelay; kit 99849 is the
## final blow's splinters plus spells/xplosion_dust_impact_noflash.m2 (FDID 522081).
const TIMBER_SPELL := 269331
const TIMBER_VISUAL := 70228
const CHOP_KIT := 97409
const CHOP_KIT_DELAY := 1.0
const DUST_KIT := 99849

const STEP := 1.0 / 30.0
## The chopper loops EmoteWork (AnimationData 62, the loop Harvesting Timber's SpellVisualAnim
## 359411 plays): 1333 ms per swing on humanmale_hd (skel 2138400), so a chop lands each loop.
const WORK_ANIM := 62
const WORK_LOOP := 1.333
const CHOP_TIMES := [1.2, 1.2 + WORK_LOOP, 1.2 + 2.0 * WORK_LOOP]
## Where in the EmoteWork loop the downswing lands, read off a 30 fps capture of the loop: the
## overhead wind-up peaks near 0.62 s and the strike bottoms out at 0.72 s.
const IMPACT_PHASE := 0.72
const FALL_TIME := 4.4
const END_TIME := 12.8
## The in-world default camera (camera_control_data.rs CameraState::default, DEFAULT_CAMERA_FOV):
## 15 yd behind the focus, pitched -0.3 rad, 90 degree vertical field of view.
const GAMEPLAY_DISTANCE := 15.0
const GAMEPLAY_PITCH := -0.3
const GAMEPLAY_FOV := 90.0
const FOCUS_HEIGHT := 1.8
## Where a chopping player stands, back from the trunk surface.
const CHOP_REACH := 1.3
## The axe cut above the trunk base; the stump keeps what is below it.
const CUT_HEIGHT := 1.0
## Branches flex and snap: the crown props the fallen trunk at about a third of its spread,
## not on its rigid outermost twigs.
const CROWN_GIVE := 0.35

var client: Node3D
var camera: Camera3D
var tree: Node3D
var fade_probe: RefCounted
var tree_start: Transform3D
var loader: RefCounted
var spawned: Array[Node3D] = []
var spawned_fades: Array[RefCounted] = []
var kit_tags := 0
var events: Array[String] = []

var base: Vector3
var normal: Vector3
var fall_dir: Vector3
var height := 0.0
var canopy_radius := 0.0
var trunk_radius := 0.5
var stand: Vector3
var rest_angle := 0.0

func _initialize() -> void:
	call_deferred("run")

func run() -> void:
	var out := OS.get_environment("TREE_FELLING_OUT")
	if out == "":
		fail("TREE_FELLING_OUT is required")
		return
	var views := OS.get_environment("TREE_FELLING_VIEWS")
	if views == "":
		views = "third:115,close:-1"
	var size := OS.get_environment("TREE_FELLING_SIZE")
	if size == "":
		size = "1920x1080"
	var parts := size.split("x")
	root.size = Vector2i(int(parts[0]), int(parts[1]))
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	for frame in 120:
		await process_frame
	var error: String = client.preview_world_map(MAP, TREE_POINT)
	if error != "":
		fail(error)
		return
	client.set_world_minutes(1440.0)
	client.preview_set_focus(TREE_POINT)
	camera = Camera3D.new()
	camera.far = 2000.0
	camera.near = 0.1
	root.add_child(camera)
	camera.current = true
	camera.position = TREE_POINT + Vector3(12.0, 8.0, 12.0)
	camera.look_at(TREE_POINT)
	if not await wait_for_world():
		return
	if not measure():
		return
	place_character()
	await prepare_kits()
	hide_ui(client)
	# One fade for the whole run: a fresh SceneryFade assumes opacity 1 and would leave a
	# previous view's fully faded batches transparent.
	tree_start = tree.global_transform
	fade_probe = ClassDB.instantiate("WowSceneryFadeProbe")
	fade_probe.track(tree)
	if OS.get_environment("TREE_FELLING_PROBE") == "1":
		for view in views.split(","):
			frame_view(view)
			await settle(20)
			var path := "%s/probe_%s.png" % [out, view.replace(":", "_")]
			root.get_texture().get_image().save_png(path)
			print("TREE_FELLING_PROBE_STILL ", path)
		quit(0)
		return
	for view in views.split(","):
		var dir := "%s/%s" % [out, view.replace(":", "_")]
		DirAccess.make_dir_recursive_absolute(dir)
		await capture(view, dir)
	var log := FileAccess.open("%s/events.txt" % out, FileAccess.WRITE)
	log.store_string("\n".join(events) + "\n")
	print("TREE_FELLING_DONE ", out)
	quit(0)

## Waits for the terrain, the light and the tree's placement.
func wait_for_world() -> bool:
	var deadline := Time.get_ticks_msec() + 240000
	var lit := false
	var stable := 0
	while Time.get_ticks_msec() < deadline:
		await process_frame
		camera.current = true
		if not lit:
			lit = String(client.preview_world_lighting(TREE_POINT, camera.position)) == ""
			continue
		var objects: Dictionary = client.account_state().world_objects
		tree = client.find_child("Doodad%d" % TREE_UID, true, false) as Node3D
		if tree != null and int(objects.pending) == 0:
			stable += 1
			if stable >= 30:
				return true
		else:
			stable = 0
	fail("tree Doodad%d or the object queue did not settle (tree=%s)" % [TREE_UID, tree])
	return false

## Trunk base, fall direction (the steepest descent within 35 degrees of downhill, away from
## the uphill player), the terrain profile under the fall and the landing angle where the
## tree's own vertices first touch it.
func measure() -> bool:
	base = tree.global_position
	var probe: Dictionary = client.preview_probe_surface(base.x, base.z, base.y + 5.0)
	var ground := float(probe.get("terrain", NAN))
	if is_nan(ground):
		fail("no terrain under the tree at %s" % base)
		return false
	var box := world_box(tree)
	height = box.end.y - base.y
	canopy_radius = maxf(box.size.x, box.size.z) * 0.5
	var downhill := surface_normal(base, 2.5)
	downhill = Vector3(downhill.x, 0.0, downhill.z).normalized()
	var best_drop := -INF
	for degrees in range(-35, 40, 5):
		var direction := downhill.rotated(Vector3.UP, deg_to_rad(degrees))
		var at := base + direction * height * 0.8
		var drop := base.y - ground_at(at.x, at.z, base.y + 10.0)
		if drop > best_drop:
			best_drop = drop
			fall_dir = direction
	var spacing := 0.5
	var profile := PackedFloat32Array()
	for i in int(ceil((height + canopy_radius) / spacing)) + 1:
		var at := base + fall_dir * i * spacing
		profile.append(ground_at(at.x, at.z, base.y + 10.0) - base.y)
	var points := PackedVector2Array()
	for vertex in world_vertices(tree):
		var offset := vertex - base
		# The cut leaves everything below chop height on the stump.
		if offset.y > CUT_HEIGHT:
			points.append(Vector2(offset.dot(fall_dir) * CROWN_GIVE, offset.y))
	rest_angle = FellAnimation.landing_angle(points, profile, spacing)
	var land := base + fall_dir * height * 0.6
	normal = surface_normal(Vector3(land.x, ground_at(land.x, land.z, base.y + 10.0), land.z), 3.0)
	# elwynntreemid01's trunk vertices sit 0.42 yd from its axis at the base (unscaled).
	trunk_radius = 0.42 * tree.global_transform.basis.get_scale().x
	stand = base - fall_dir * (trunk_radius + CHOP_REACH)
	stand.y = ground_at(stand.x, stand.z, base.y + 5.0)
	print("TREE_FELLING_TREE node=%s base=%s ground=%.2f fall=%s drop_at_%.1f=%.2f rest=%.1f landing_normal=%s height=%.1f crown_radius=%.1f points=%d scale=%s" % [
		tree.name, base, ground, fall_dir, height * 0.8, best_drop, rad_to_deg(rest_angle),
		normal, height, canopy_radius, points.size(), tree.global_transform.basis.get_scale()])
	print("TREE_FELLING_PROFILE ", profile)
	return true

func world_vertices(node: Node3D) -> PackedVector3Array:
	var out := PackedVector3Array()
	for mesh in node.find_children("*", "MeshInstance3D", true, false):
		var instance := mesh as MeshInstance3D
		if instance.mesh == null:
			continue
		for surface in instance.mesh.get_surface_count():
			var arrays := instance.mesh.surface_get_arrays(surface)
			for vertex in arrays[Mesh.ARRAY_VERTEX] as PackedVector3Array:
				out.append(instance.global_transform * vertex)
	return out

func surface_normal(at: Vector3, radius: float) -> Vector3:
	var near := at.y + 10.0
	var dhdx := (ground_at(at.x + radius, at.z, near) - ground_at(at.x - radius, at.z, near)) / (2.0 * radius)
	var dhdz := (ground_at(at.x, at.z + radius, near) - ground_at(at.x, at.z - radius, near)) / (2.0 * radius)
	return Vector3(-dhdx, 1.0, -dhdz).normalized()

func ground_at(x: float, z: float, near: float) -> float:
	return float(client.preview_probe_surface(x, z, near).terrain)

## World bounds of the model's meshes from their vertex data: a skinned batch's instance AABB
## is inflated far past its bind-pose vertices.
func world_box(node: Node3D) -> AABB:
	var box := AABB()
	var first := true
	for mesh in node.find_children("*", "MeshInstance3D", true, false):
		var instance := mesh as MeshInstance3D
		if not instance.visible or instance.mesh == null:
			continue
		var local := instance.global_transform * instance.mesh.get_aabb()
		box = local if first else box.merge(local)
		first = false
	return box

## A bare player (human male) where a chopper would stand, facing the trunk.
func place_character() -> void:
	# preview_add_character turns the model by `yaw` about +Y; the model faces +X at zero.
	var yaw := atan2(-fall_dir.z, fall_dir.x)
	var error: String = client.preview_character(1, 1, 0, stand, yaw)
	if error != "":
		print("TREE_FELLING_WARNING character: ", error)

## Loads the kits' models before the timeline needs them, so a kit starts the frame it is asked.
func prepare_kits() -> void:
	var below := base - Vector3(0.0, 500.0, 0.0)
	for kit in [CHOP_KIT, DUST_KIT]:
		var deadline := Time.get_ticks_msec() + 60000
		while Time.get_ticks_msec() < deadline:
			var result: String = client.preview_spell_kit(TIMBER_VISUAL, kit, TIMBER_SPELL, below)
			if result == "":
				break
			if result != "preparing":
				print("TREE_FELLING_WARNING kit %d: %s" % [kit, result])
				break
			await process_frame
	client.preview_clear_kits()

## The preview keys a kit by (visual, kit, spell) and starts it once. The spell only tags
## detached effects, so each burst passes its own tag.
func start_kit(kit: int, at: Vector3) -> void:
	kit_tags += 1
	var result: String = client.preview_spell_kit(TIMBER_VISUAL, kit, TIMBER_SPELL * 100 + kit_tags, at)
	if result != "":
		print("TREE_FELLING_WARNING kit %d at %s: %s" % [kit, at, result])

## `view` is "third[:orbit degrees]" (the in-world default camera orbited off the player's
## back, default 50) or "close[:side]" (low beside the trunk, side 1 or -1).
func frame_view(view: String) -> void:
	var parts := view.split(":")
	var side := Vector3.UP.cross(fall_dir).normalized()
	if parts[0] == "overview":
		# Probe only: high and to the side, to check the pick, the stand and the fall corridor.
		camera.fov = 70.0
		camera.position = base + side * 22.0 - fall_dir * 4.0 + Vector3.UP * 18.0
		camera.look_at(base + fall_dir * 5.0)
	elif parts[0] == "close":
		# Low beside the trunk, a little downhill of it: the cut, the hinge, the trunk sweeping
		# across and the stump swap fill the frame.
		var sign := float(parts[1]) if parts.size() > 1 else 1.0
		camera.fov = 60.0
		camera.position = base + side * sign * 7.0 + fall_dir * 1.5 + Vector3.UP * 1.5
		camera.position.y = maxf(camera.position.y, ground_at(camera.position.x, camera.position.z, base.y + 10.0) + 1.5)
		camera.look_at(base + fall_dir * 3.0 + Vector3.UP * 1.5)
	else:
		# A player orbits the camera; looking straight down the fall hides the fallen tree
		# behind the slope's crest.
		var orbit := deg_to_rad(float(parts[1]) if parts.size() > 1 else 50.0)
		var focus := stand + Vector3.UP * FOCUS_HEIGHT
		var behind := (-fall_dir).rotated(Vector3.UP, orbit)
		camera.fov = GAMEPLAY_FOV
		camera.position = focus + behind * cos(GAMEPLAY_PITCH) * GAMEPLAY_DISTANCE \
			+ Vector3.UP * -sin(GAMEPLAY_PITCH) * GAMEPLAY_DISTANCE
		camera.look_at(focus)
	camera.current = true

func settle(frames: int) -> void:
	for frame in frames:
		camera.current = true
		await process_frame
		await RenderingServer.frame_post_draw

## Plays the whole felling once for `view` and saves every step.
func capture(view: String, dir: String) -> void:
	reset_scene()
	frame_view(view)
	await settle(30)
	var fell := FellAnimation.new()
	root.add_child(fell)
	# Ready re-enables `_process`; the capture advances it once per saved frame instead.
	fell.set_process(false)
	var first_frame := Engine.get_process_frames()
	fell.setup(tree, base, fall_dir, rest_angle, normal, fade_probe.set_opacity)
	var chop_at := base - fall_dir * trunk_radius + Vector3.UP * CUT_HEIGHT
	var kits_started := 0
	var chopped := 0
	var falling := false
	var landed := false
	var swapped := false
	var standing := false
	var frames := int(round(END_TIME / STEP))
	for frame in frames:
		var t := frame * STEP
		if kits_started < CHOP_TIMES.size() and t + 1e-4 >= CHOP_TIMES[kits_started] - CHOP_KIT_DELAY:
			start_kit(CHOP_KIT, chop_at)
			kits_started += 1
		if chopped < CHOP_TIMES.size() and t + 1e-4 >= CHOP_TIMES[chopped]:
			fell.chop()
			chopped += 1
			events.append("%s chop %d frame %d" % [view, chopped, frame])
		if not falling and t + 1e-4 >= FALL_TIME:
			fell.fell()
			falling = true
			events.append("%s fall frame %d" % [view, frame])
		var before: int = fell.phase
		fell.advance(STEP)
		if not landed and before == FellAnimation.Phase.FALLING and fell.phase != before:
			landed = true
			events.append("%s land frame %d" % [view, frame])
			var along := fall_dir * sin(rest_angle) + Vector3.UP * cos(rest_angle)
			start_kit(DUST_KIT, base + along * (height - canopy_radius) - normal * canopy_radius * 0.6)
			start_kit(DUST_KIT, base + along * (height * 0.35))
		if not swapped and fell.phase == FellAnimation.Phase.FADING:
			swapped = true
			events.append("%s fade frame %d" % [view, frame])
			spawn_remains()
		for probe in spawned_fades:
			probe.set_opacity(fell.fade_amount())
		# preview_character_clip plays a clip and advances it by the given time; the player then
		# runs on the 1/30 s clock. Start the loop so its strike meets the first chop; after
		# the last chop's follow-through the chopper crossfades to Stand (0) to watch.
		var clip := -1
		var advance := 0.0
		if frame == 0:
			clip = WORK_ANIM
			advance = fposmod(IMPACT_PHASE - CHOP_TIMES[0], WORK_LOOP)
		elif not standing and t >= CHOP_TIMES[-1] + 0.45:
			clip = 0
			standing = true
		if clip >= 0:
			var clip_error: String = client.preview_character_clip(0, clip, advance * 1000.0)
			if clip_error != "":
				print("TREE_FELLING_WARNING clip %d: %s" % [clip, clip_error])
		camera.current = true
		# One engine step per saved frame: particles and kit delays run on the same 1/30 s clock
		# as the felling. Reading the viewport waits for the render thread's last frame.
		await process_frame
		root.get_texture().get_image().save_png("%s/frame_%04d.png" % [dir, frame])
	fell.queue_free()
	print("TREE_FELLING_CAPTURED view=%s frames=%d engine_frames=%d dir=%s" % [
		view, frames, Engine.get_process_frames() - first_frame, dir])

## The stump on the trunk base and the log pile beside it, faded in under the falling tree.
func spawn_remains() -> void:
	var side := Vector3.UP.cross(fall_dir).normalized()
	var stump := load_model(STUMP_FDID)
	var logs := load_model(LOGS_FDID)
	if stump != null:
		var yaw := Basis(Vector3.UP, atan2(fall_dir.x, fall_dir.z))
		var fit := trunk_radius / STUMP_TOP_RADIUS
		stump.global_transform = Transform3D(yaw.scaled(Vector3.ONE * fit), base)
	if logs != null:
		# On the fall line just below the stump, where the trunk lay.
		var at := base + fall_dir * 2.4 + side * 0.4
		at.y = ground_at(at.x, at.z, base.y + 5.0)
		var up := surface_normal(at, 1.5)
		var across := side.slide(up).normalized()
		logs.global_transform = Transform3D(Basis(across, up, across.cross(up)).orthonormalized(), at)

func load_model(fdid: int) -> Node3D:
	if loader == null:
		loader = ClassDB.instantiate("WowAssetLoader")
	var loaded: Dictionary = loader.load_m2("res://../data/models/%d.m2" % fdid)
	if loaded.has("error"):
		print("TREE_FELLING_WARNING model %d: %s" % [fdid, loaded.error])
		return null
	var missing: PackedInt32Array = loaded.get("missing_texture_fdids", PackedInt32Array())
	if not missing.is_empty():
		print("TREE_FELLING_WARNING model %d missing textures %s" % [fdid, missing])
	var node: Node3D = loaded.node
	root.add_child(node)
	bind_scene_light(node)
	var probe: RefCounted = ClassDB.instantiate("WowSceneryFadeProbe")
	probe.track(node)
	probe.set_opacity(0.0)
	spawned.append(node)
	spawned_fades.append(probe)
	var box := world_box(node)
	print("TREE_FELLING_REMAINS fdid=%d box=%s" % [fdid, box])
	return node

## What the world's `TerrainLight::bind_model` (lighting/mod.rs) does to placed doodads: read
## the scene light and fog. A loader-built model otherwise keeps its full-bright defaults.
func bind_scene_light(node: Node3D) -> void:
	for mesh in node.find_children("Batch*", "MeshInstance3D", false, false):
		var instance := mesh as MeshInstance3D
		var material := instance.get_active_material(0) as ShaderMaterial
		if material == null:
			continue
		material = material.duplicate() as ShaderMaterial
		material.set_shader_parameter("scene_light", true)
		material.set_shader_parameter("fog_mode", 1)
		material.set_shader_parameter("fog_opacity", 1.0)
		instance.material_override = material

## The tree back at its placement, opaque and shown, without the previous view's remains.
func reset_scene() -> void:
	tree.global_transform = tree_start
	tree.visible = true
	fade_probe.set_opacity(1.0)
	for node in spawned:
		node.queue_free()
	spawned.clear()
	spawned_fades.clear()
	client.preview_clear_kits()

func hide_ui(node: Node) -> void:
	for child in node.get_children():
		if child is CanvasLayer:
			child.visible = false
		elif child is Control:
			child.hide()
		else:
			hide_ui(child)

func fail(message: String) -> void:
	push_error(message)
	quit(1)
