extends SceneTree

# Run in a private Wayland/Vulkan cage; the parent checks the child renderer's stderr.
const CHILD_ARGUMENT := "--shadowy-overlay-capacity-child"
const INSTANCE_COUNT := 4100
const BOXES_PER_ROW := 64
const FAILURE_MARKERS := [
	"Too many instances using shader instance variables",
	"instance_buffer_pos.has",
	"Shader compilation failed",
	"Shader compilation error",
]

func _initialize() -> void:
	call_deferred("run_test")

func run_test() -> void:
	if OS.get_cmdline_user_args().has(CHILD_ARGUMENT):
		await render_m2_instances()
		return
	if load("res://tests/shadowy_effect_live.gd") == null:
		fail("Could not parse the target-only live fixture")
		return
	var output: Array = []
	var arguments := PackedStringArray([
		"--path", ProjectSettings.globalize_path("res://"),
		"--display-driver", "wayland",
		"--rendering-driver", "vulkan",
		"--audio-driver", "Dummy",
		"--script", ProjectSettings.globalize_path("res://tests/shadowy_overlay_contract.gd"),
		"--", CHILD_ARGUMENT,
	])
	var exit_code := OS.execute(OS.get_executable_path(), arguments, output, true)
	var log := ""
	for line in output:
		log += str(line) + "\n"
	if exit_code != 0:
		fail("M2 renderer capacity child exited %d: %s" % [exit_code, log])
		return
	for marker in FAILURE_MARKERS:
		if log.contains(marker):
			fail("M2 instance-uniform capacity fixture found renderer failure: " + marker)
			return
	if not log.contains("M2_INSTANCE_CAPACITY_READY count=%d" % INSTANCE_COUNT):
		fail("M2 renderer capacity child did not complete: " + log)
		return
	print("SHADOWY_OVERLAY_CONTRACT_PASS m2_instances=%d instance_uniform_overflow=none" % INSTANCE_COUNT)
	quit(0)

func render_m2_instances() -> void:
	var shader := load("res://shaders/m2.gdshader") as Shader
	if shader == null:
		fail("Could not load the shared M2 shader")
		return
	var overlay_shader := load("res://shaders/shadowy_overlay.gdshader") as Shader
	if overlay_shader == null:
		fail("Could not load the ShadowyEffect overlay shader")
		return
	var material := ShaderMaterial.new()
	material.shader = shader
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
		var instance := MeshInstance3D.new()
		instance.mesh = mesh
		instance.material_override = material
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
	await process_frame
	await RenderingServer.frame_post_draw
	print("M2_INSTANCE_CAPACITY_READY count=%d" % INSTANCE_COUNT)
	quit(0)

func fail(message: String) -> void:
	push_error(message)
	quit(1)
