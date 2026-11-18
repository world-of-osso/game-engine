extends SceneTree

## Hardware pixel regression for the production Water shader: an opaque red box can be
## seen in the water only when the option and material are both enabled. A blue box below
## the surface is transmission, never a reflection. This scene needs no extracted assets.
const SIZE := Vector2i(320, 180)
const SETTING := "water_scene_reflections"
const BOX_POSITION := Vector3(0.0, 2.2, -12.0)
const REFERENCE_COLOR := Color(1.0, 0.02, 0.02)

var viewport: SubViewport
var camera: Camera3D
var water: ShaderMaterial
var source: MeshInstance3D

func _initialize() -> void:
	call_deferred("run")

func run() -> void:
	if RenderingServer.get_rendering_device() == null:
		fail("Forward+ GPU fixture requires a rendering device")
		return
	make_scene()
	# Check that the default resource-global is Off, not just that a forced Off is safe.
	var before := await capture()
	RenderingServer.global_shader_parameter_set(SETTING, true)
	var after := await capture()
	var reflected_pixel := Vector2i(camera.unproject_position(Vector3(BOX_POSITION.x, -BOX_POSITION.y, BOX_POSITION.z + 0.45)))
	var reflected := red_gain(before, after, reflected_pixel)
	if reflected < 22:
		fail("Exterior opaque geometry did not reflect: red gain pixels=%d at %s" % [reflected, reflected_pixel])
		return
	water.set_shader_parameter("reflects_scene", false)
	var ineligible := await capture()
	if ineligible.get_data() != before.get_data():
		fail("Ineligible Water material did not preserve the old pixels")
		return
	water.set_shader_parameter("reflects_scene", true)
	water.set_shader_parameter("interior", true)
	var interior := await capture()
	if interior.get_data() != before.get_data():
		fail("Interior Water unexpectedly reflected opaque geometry")
		return
	water.set_shader_parameter("interior", false)
	source.hide()
	var miss := await capture()
	RenderingServer.global_shader_parameter_set(SETTING, false)
	var baseline := await capture()
	if miss.get_data() != baseline.get_data():
		fail("A ray without an above-water hit changed transmission (submerged control)")
		return
	print("WATER_SCENE_REFLECTION_PIXELS_PASS gains=", reflected, " exact_ineligible=true exact_interior=true exact_miss=true")
	quit(0)

func make_scene() -> void:
	viewport = SubViewport.new()
	viewport.size = SIZE
	viewport.own_world_3d = true
	viewport.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	root.add_child(viewport)
	var environment := WorldEnvironment.new()
	environment.environment = Environment.new()
	environment.environment.background_mode = Environment.BG_COLOR
	environment.environment.background_color = Color(0.08, 0.08, 0.08)
	viewport.add_child(environment)
	camera = Camera3D.new()
	camera.far = 160.0
	viewport.add_child(camera)
	camera.look_at_from_position(Vector3(0.0, 4.0, 8.0), Vector3(0.0, 1.0, -12.0))
	camera.current = true
	water = ShaderMaterial.new()
	water.shader = load("res://shaders/water.gdshader")
	water.set_shader_parameter("reflects_scene", true)
	water.set_shader_parameter("color_source", 0)
	var plane := MeshInstance3D.new()
	plane.mesh = water_plane()
	plane.set_surface_override_material(0, water)
	viewport.add_child(plane)
	var clock := root.get_node("M2MaterialClock")
	clock.set_process(false)
	RenderingServer.global_shader_parameter_set("underwater_fog", Vector3(0.0, 160.0, 0.0))
	RenderingServer.global_shader_parameter_set("ocean_close", Vector4.ZERO)
	RenderingServer.global_shader_parameter_set("ocean_far", Vector4.ZERO)
	source = add_box(BOX_POSITION, Vector3(3.0, 4.4, 0.9), REFERENCE_COLOR)
	add_box(Vector3(4.0, -2.0, -12.0), Vector3(3.0, 2.0, 2.0), Color(0.02, 0.05, 1.0))

func water_plane() -> ArrayMesh:
	# The actual Water vertex contract: a nonzero UV2.y is a wet vertex.
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = PackedVector3Array([Vector3(-40, 0, 10), Vector3(40, 0, 10), Vector3(-40, 0, -40), Vector3(40, 0, -40)])
	arrays[Mesh.ARRAY_TEX_UV2] = PackedVector2Array([Vector2(0, 1), Vector2(0, 1), Vector2(0, 1), Vector2(0, 1)])
	arrays[Mesh.ARRAY_INDEX] = PackedInt32Array([0, 1, 2, 2, 1, 3])
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	return mesh

func add_box(center: Vector3, size: Vector3, color: Color) -> MeshInstance3D:
	var shape := BoxMesh.new()
	shape.size = size
	var material := StandardMaterial3D.new()
	material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	material.albedo_color = color
	var body := MeshInstance3D.new()
	body.position = center
	body.mesh = shape
	body.material_override = material
	viewport.add_child(body)
	return body

func capture() -> Image:
	for frame in 3:
		await RenderingServer.frame_post_draw
	return viewport.get_texture().get_image()

func red_gain(before: Image, after: Image, center: Vector2i) -> int:
	var rect := Rect2i(center - Vector2i(8, 8), Vector2i(17, 17)).intersection(Rect2i(Vector2i.ZERO, SIZE))
	var count := 0
	for y in range(rect.position.y, rect.end.y):
		for x in range(rect.position.x, rect.end.x):
			var base := before.get_pixel(x, y)
			var reflected := after.get_pixel(x, y)
			if reflected.r - base.r > 0.10 and absf(reflected.g - base.g) < 0.06:
				count += 1
	return count

func fail(reason: String) -> void:
	printerr("WATER_SCENE_REFLECTION_PIXELS_FAIL: ", reason)
	quit(1)
