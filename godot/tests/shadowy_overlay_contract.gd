extends SceneTree

const INSTANCE_COUNT := 4100
const BOXES_PER_ROW := 64

func _initialize() -> void:
	print("SHADOWY_TEST_INITIALIZE")
	call_deferred("run_test")

func run_test() -> void:
	print("SHADOWY_TEST_RUN")
	print("SHADOWY_TEST_LIVE_FIXTURE_LOAD")
	if load("res://tests/shadowy_effect_live.gd") == null:
		fail("Could not parse the target-only live fixture")
		return
	print("SHADOWY_TEST_SHADER_LOAD")
	var m2_shader := load("res://shaders/m2.gdshader") as Shader
	var overlay_shader := load("res://shaders/shadowy_overlay.gdshader") as Shader
	if m2_shader == null or overlay_shader == null:
		fail("Could not load the shared M2 or ShadowyEffect overlay shader")
		return
	var m2_material := ShaderMaterial.new()
	m2_material.shader = m2_shader
	var overlay_material := ShaderMaterial.new()
	overlay_material.shader = overlay_shader
	overlay_material.set_shader_parameter("shadowy_strength", 1.0)
	var mesh := BoxMesh.new()
	mesh.size = Vector3.ONE * 0.2
	var world := Node3D.new()
	root.add_child(world)
	var camera := Camera3D.new()
	camera.position = Vector3(0.0, 0.0, 60.0)
	camera.current = true
	world.add_child(camera)
	for index in range(INSTANCE_COUNT):
		if index % 1000 == 0:
			print("SHADOWY_TEST_MESHES", index)
		var instance := MeshInstance3D.new()
		instance.mesh = mesh
		instance.material_override = m2_material
		instance.position = Vector3(
			(float(index % BOXES_PER_ROW) - 31.5) * 0.4,
			(float(index / BOXES_PER_ROW) - 31.5) * 0.4,
			0.0
		)
		world.add_child(instance)
	var overlay_instance := MeshInstance3D.new()
	overlay_instance.mesh = mesh
	overlay_instance.material_overlay = overlay_material
	overlay_instance.position = Vector3(0.0, 0.0, 0.2)
	world.add_child(overlay_instance)
	print("SHADOWY_TEST_WAIT_FRAME")
	await process_frame
	print("SHADOWY_TEST_WAIT_DRAW")
	await RenderingServer.frame_post_draw
	print("M2_INSTANCE_CAPACITY_READY count=%d" % INSTANCE_COUNT)
	quit(0)

func fail(message: String) -> void:
	push_error(message)
	quit(1)
