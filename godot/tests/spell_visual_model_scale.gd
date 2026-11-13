extends SceneTree

# Real model-and-kit capture for the shared attached spell-model scale.
# Run inside the private cage with -s res://tests/spell_visual_model_scale.gd.
const CASES: Array[Dictionary] = [
	{"name": "zandalari", "race": 31, "class_id": 2, "sex": 0},
	{"name": "gnome", "race": 7, "class_id": 2, "sex": 0},
]
const VISUAL_ID := 46834
const KIT_ID := 266453
const SPELL_ID := 642
const MODEL_ID := 1127086
# Authored Scale from active SpellVisualKitModelAttach for KIT_ID.
const AUTHORED_MODEL_SCALE := 1.2
const REFERENCE_PLAYER_MODEL_HEIGHT := 2.117911
const WAIT_FRAMES := 5400
const SCALE_TOLERANCE := 0.01
const NORMALIZATION_TOLERANCE := 0.001

var camera: Camera3D
var fixture: Node3D
var output_dir := ""
var records: Array[Dictionary] = []

func _initialize() -> void:
	call_deferred("run_test")

func run_test() -> void:
	root.size = Vector2i(1280, 720)
	output_dir = OS.get_environment("SPELL_CENSUS_OUTPUT")
	if not output_dir.is_empty() and DirAccess.make_dir_recursive_absolute(output_dir) != OK:
		fail("cannot create capture directory: " + output_dir)
		return
	var stage := Node3D.new()
	stage.name = "SpellVisualScaleStage"
	root.add_child(stage)
	add_environment(stage)
	camera = add_camera(stage)
	fixture = ClassDB.instantiate("SpellCensusFixture") as Node3D
	if fixture == null:
		fail("SpellCensusFixture is unavailable")
		return
	stage.add_child(fixture)
	for case in CASES:
		var result: Dictionary = await capture_case(case)
		if result.is_empty():
			return
		records.append(result)
	var zandalari := records[0]
	var gnome := records[1]
	var body_ratio: float = zandalari.body_height / gnome.body_height
	var effect_ratio: float = zandalari.effect_scale.y / gnome.effect_scale.y
	if absf(effect_ratio / body_ratio - 1.0) > SCALE_TOLERANCE:
		fail("effect scale ratio %.4f does not follow body height ratio %.4f" % [effect_ratio, body_ratio])
		return
	var report := {
		"spell_id": SPELL_ID,
		"visual_id": VISUAL_ID,
		"kit_id": KIT_ID,
		"effect_model_id": MODEL_ID,
		"active_data_root": "data/db2/active",
		"cases": records,
		"body_height_ratio": body_ratio,
		"effect_scale_ratio": effect_ratio,
	}
	if not output_dir.is_empty():
		var file := FileAccess.open(output_dir.path_join("scale-results.json"), FileAccess.WRITE)
		if file == null:
			fail("cannot write scale-results.json")
			return
		file.store_string(JSON.stringify(report, "\t"))
		file.flush()
	print("PASS: Divine Shield attached model scale follows Zandalari/Gnome body mesh ratio %.4f" % body_ratio)
	quit(0)

func capture_case(case: Dictionary) -> Dictionary:
	var error: String = fixture.begin_caster(case.race, case.class_id, case.sex)
	if not error.is_empty():
		fail("begin %s caster: %s" % [case.name, error])
		return {}
	var caster_state: Dictionary = await wait_caster()
	if not String(caster_state.get("error", "")).is_empty() or not caster_state.get("ready", false):
		fail("%s caster failed: %s" % [case.name, caster_state])
		return {}
	var caster := fixture.get_node_or_null("NpcModel") as Node3D
	if caster == null:
		fail("%s caster model is missing" % case.name)
		return {}
	var body_bounds := visible_mesh_bounds(caster)
	if body_bounds.size.y <= 0.0:
		fail("%s body has no visible mesh height" % case.name)
		return {}
	var header_bounds: AABB = caster.get_meta("m2_bounds")
	var baseline: Image = await capture_image()
	if not save_image(case.name + "-baseline.png", baseline):
		return {}
	error = fixture.prepare_kit(VISUAL_ID, KIT_ID, SPELL_ID)
	if not error.is_empty():
		fail("prepare Divine Shield for %s: %s" % [case.name, error])
		return {}
	var kit_state: Dictionary = await wait_kit()
	if not String(kit_state.get("error", "")).is_empty() or not kit_state.get("ready", false):
		fail("Divine Shield kit failed for %s: %s" % [case.name, kit_state])
		return {}
	var started: Dictionary = fixture.start_kit()
	if not String(started.get("error", "")).is_empty():
		fail("start Divine Shield for %s: %s" % [case.name, started])
		return {}
	var effect: Node3D
	var effect_bounds := AABB()
	var effect_image: Image
	for frame in range(5):
		await process_frame
		error = fixture.tick(0.1, camera.global_transform)
		if not error.is_empty():
			fail("advance %s effect: %s" % [case.name, error])
			return {}
		await RenderingServer.frame_post_draw
		effect = find_spell_effect()
		if effect == null:
			continue
		var state: Dictionary = fixture.capture_state()
		if not state.active_models.has(MODEL_ID):
			fail("%s effect model %d is not active: %s" % [case.name, MODEL_ID, state])
			return {}
		if not effect.has_meta("m2_bounds"):
			fail("%s effect model has no authored bounds" % case.name)
			return {}
		effect_bounds = effect.get_meta("m2_bounds")
		if effect_bounds.size.y <= 0.0:
			fail("%s effect model has invalid authored bounds" % case.name)
			return {}
		if frame == 4:
			effect_image = root.get_texture().get_image()
			if not save_image(case.name + "-effect-0.5.png", effect_image):
				return {}
	if effect == null or effect_image == null:
		fail("%s attached effect did not render" % case.name)
		return {}
	var scale := effect.transform.basis.get_scale()
	var uniform_error := maxf(absf(scale.x - scale.y), absf(scale.z - scale.y))
	if uniform_error > 0.001:
		fail("%s effect scale is not uniform: %s" % [case.name, scale])
		return {}
	var expected_scale := AUTHORED_MODEL_SCALE * body_bounds.size.y / REFERENCE_PLAYER_MODEL_HEIGHT
	if absf(scale.y - expected_scale) > NORMALIZATION_TOLERANCE:
		fail("%s effect scale %.4f does not match Human-normalized scale %.4f" % [case.name, scale.y, expected_scale])
		return {}
	if baseline.get_data() == effect_image.get_data():
		fail("%s image did not change when the spell effect started" % case.name)
		return {}
	return {
		"name": case.name,
		"race": case.race,
		"class_id": case.class_id,
		"sex": case.sex,
		"body_height": body_bounds.size.y,
		"m2_header_height": header_bounds.size.y,
		"effect_m2_header_height": effect_bounds.size.y,
		"effect_scale": {"x": scale.x, "y": scale.y, "z": scale.z},
		"expected_effect_scale": expected_scale,
		"active_models": Array(fixture.capture_state().active_models),
		"outfit": fixture.outfit_state(),
	}

func wait_caster() -> Dictionary:
	for frame in WAIT_FRAMES:
		await process_frame
		var state: Dictionary = fixture.poll_caster()
		if not String(state.error).is_empty() or state.ready:
			return state
	return {"error": "caster load timed out", "ready": false}

func wait_kit() -> Dictionary:
	for frame in WAIT_FRAMES:
		await process_frame
		var state: Dictionary = fixture.poll_kit()
		if not String(state.error).is_empty() or state.ready:
			return state
	return {"error": "kit load timed out", "ready": false}

func find_spell_effect() -> Node3D:
	for candidate in fixture.find_children("SpellEffect*", "Node3D", true, false):
		if candidate.name != "SpellEffects":
			return candidate as Node3D
	return null

func visible_mesh_bounds(model: Node3D) -> AABB:
	var result := AABB()
	var found := false
	for child in model.get_children():
		if child is MeshInstance3D:
			var bounds: AABB = child.get_aabb()
			result = bounds if not found else result.merge(bounds)
			found = true
	return result

func capture_image() -> Image:
	await process_frame
	await RenderingServer.frame_post_draw
	return root.get_texture().get_image()

func save_image(filename: String, image: Image) -> bool:
	if output_dir.is_empty():
		return true
	if image.save_png(output_dir.path_join(filename)) == OK:
		return true
	fail("cannot save " + filename)
	return false

func add_environment(stage: Node3D) -> void:
	var environment := Environment.new()
	environment.background_mode = Environment.BG_COLOR
	environment.background_color = Color(0.05, 0.06, 0.08)
	environment.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	environment.ambient_light_color = Color.WHITE
	environment.ambient_light_energy = 0.4
	environment.tonemap_mode = Environment.TONE_MAPPER_LINEAR
	var world := WorldEnvironment.new()
	world.environment = environment
	stage.add_child(world)
	var light := DirectionalLight3D.new()
	light.light_color = Color.WHITE
	light.shadow_enabled = true
	light.rotation = Vector3(-0.9, -0.6, 0.0)
	stage.add_child(light)

func add_camera(stage: Node3D) -> Camera3D:
	var result := Camera3D.new()
	result.fov = 45.0
	result.position = Vector3(0.0, 2.65, 5.5)
	stage.add_child(result)
	result.look_at(Vector3(0.0, 1.55, 0.0))
	result.current = true
	return result

func fail(message: String) -> void:
	push_error(message)
	quit(1)
