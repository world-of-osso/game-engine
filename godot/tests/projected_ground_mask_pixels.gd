extends SceneTree

const DATA := "res://../data/"
const SIZE := 768
const BACKGROUND := Color(0.0, 0.0, 0.5)
const ADDRESS_WRAP_UV := 0b011
const ADDRESS_BORDER := 0b100
const ADDRESS_BITS_PER_SLOT := 3
# Selects a visible mask texel for the fixture; the shader does not discard at this threshold.
const MASK_SAMPLE_MIN_ALPHA := 32.0 / 255.0
const ENTRY2_LOW_ALPHA_TEXEL := 125.0 / 255.0
const CORNER_UVS := [Vector2(0.02, 0.02), Vector2(0.98, 0.02), Vector2(0.02, 0.98), Vector2(0.98, 0.98)]
const CASES := [
	{"name": "consecration", "fdid": 1248077, "node": 0, "mask": 1248079},
	{"name": "death_and_decay_batch_0", "fdid": 1522961, "node": 1, "mask": 1603903},
	{"name": "death_and_decay_batch_1", "fdid": 1522961, "node": 2, "mask": 1612964},
]

var loader: Object
var viewport: SubViewport
var camera: Camera3D
var white_texture: ImageTexture
var evidence := ""
var failures: Array[String] = []

func _initialize() -> void:
	call_deferred("run_cases")

func fail(message: String) -> void:
	failures.append(message)
	push_error(message)

func make_viewport() -> void:
	viewport = SubViewport.new()
	viewport.size = Vector2i(SIZE, SIZE)
	viewport.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	viewport.own_world_3d = true
	viewport.msaa_3d = Viewport.MSAA_DISABLED
	viewport.screen_space_aa = Viewport.SCREEN_SPACE_AA_DISABLED
	root.add_child(viewport)
	var environment := Environment.new()
	environment.background_mode = Environment.BG_COLOR
	environment.background_color = BACKGROUND
	environment.ambient_light_source = Environment.AMBIENT_SOURCE_DISABLED
	environment.reflected_light_source = Environment.REFLECTION_SOURCE_DISABLED
	environment.tonemap_mode = Environment.TONE_MAPPER_LINEAR
	var world_environment := WorldEnvironment.new()
	world_environment.environment = environment
	viewport.add_child(world_environment)
	camera = Camera3D.new()
	camera.projection = Camera3D.PROJECTION_ORTHOGONAL
	camera.near = 0.01
	camera.far = 1000.0
	viewport.add_child(camera)
	camera.current = true
	var white_image := Image.create(2, 2, false, Image.FORMAT_RGBA8)
	white_image.fill(Color.WHITE)
	white_texture = ImageTexture.create_from_image(white_image)

func run_cases() -> void:
	if not ClassDB.class_exists("WowAssetLoader"):
		fail("WowAssetLoader is not registered")
		quit(1)
		return
	evidence = OS.get_environment("PROJECTED_GROUND_EVIDENCE")
	if not evidence.is_empty():
		DirAccess.make_dir_recursive_absolute(evidence)
	loader = ClassDB.instantiate("WowAssetLoader")
	make_viewport()
	for case in CASES:
		await run_case(case)
	viewport.free()
	loader = null
	if failures.is_empty():
		print("ALL PROJECTED GROUND MASK CASES PASS")
		quit(0)
	else:
		push_error("FAILED projected ground cases: %s" % ", ".join(failures))
		quit(1)

func run_case(case: Dictionary) -> bool:
	var path := DATA + "models/%d.m2" % case.fdid
	var result: Dictionary = loader.call("load_m2", path)
	if result.has("error"):
		fail("%s: model load failed: %s" % [case.name, result.error])
		return false
	var model := result.node as Node3D
	if model == null:
		fail("%s: model loader returned no Node3D" % case.name)
		return false
	viewport.add_child(model)
	var target := model.get_node_or_null("Batch%d" % case.node) as MeshInstance3D
	if target == null:
		fail("%s: projected batch node %d is absent" % [case.name, case.node])
		model.queue_free()
		return false
	var material := target.get_active_material(0) as ShaderMaterial
	if material == null:
		fail("%s: projected batch has no ShaderMaterial" % case.name)
		model.queue_free()
		return false
	var mask_result: Dictionary = loader.call("load_blp", DATA + "textures/%d.blp" % case.mask)
	if mask_result.has("error") or not mask_result.has("image"):
		fail(
			"%s: slot 2 BLP %d failed to decode: %s"
			% [case.name, case.mask, mask_result.get("error", "no image")]
		)
		model.queue_free()
		return false
	var mask_image := mask_result.image as Image
	if mask_image == null or mask_image.is_empty():
		fail("%s: slot 2 BLP %d decoded to an empty image" % [case.name, case.mask])
		model.queue_free()
		return false
	var mask_texture := ImageTexture.create_from_image(mask_image)
	if not assert_mapping_is_configured(case, material):
		model.queue_free()
		return false
	fit_camera(target)
	var loaded_opacity = material.get_shader_parameter("transparency")
	var loaded_weights = material.get_shader_parameter("texture_weights")
	var loaded_color = material.get_shader_parameter("mesh_color")
	print(
		"%s: loaded opacity=%s weights=%s color=%s"
		% [case.name, loaded_opacity, loaded_weights, loaded_color]
	)
	# The model's material animation re-samples its tracks whenever they change, which would
	# overwrite the fixture's inputs below mid-case (Death and Decay's opacity starts at 0).
	var material_animation := model.get_node_or_null("M2MaterialAnimation")
	if material_animation != null:
		material_animation.call("set_sampling", false)
	for child in model.get_children():
		if child is MeshInstance3D:
			var child_material := child.get_active_material(0) as ShaderMaterial
			if child_material != null:
				child_material.set_shader_parameter("transparency", 1.0)
				child_material.set_shader_parameter("texture_weights", Vector3.ONE)
				child_material.set_shader_parameter("mesh_color", Vector3.ONE)
	var full_model_image := await render_frame(case)
	if full_model_image == null:
		model.queue_free()
		return false
	var full_background := full_model_image.get_pixel(0, 0)
	var full_surviving := count_surviving_pixels(full_model_image, full_background)
	var full_fraction := float(full_surviving) / float(SIZE * SIZE)
	print(
		"%s: full-model surviving=%d/%d (%.2f%%)"
		% [case.name, full_surviving, SIZE * SIZE, full_fraction * 100.0]
	)
	if not evidence.is_empty():
		var full_error := full_model_image.save_png(evidence.path_join("%s-model.png" % case.name))
		if full_error != OK:
			fail("%s: cannot save full-model evidence: %s" % [case.name, error_string(full_error)])
	for child in model.get_children():
		if child is MeshInstance3D:
			child.visible = child == target
	fit_camera(target)
	var border_sampling_passed := await assert_border_sampling(case, target, material)
	if not border_sampling_passed:
		model.queue_free()
		return false
	material.set_shader_parameter("transparency", 1.0)
	material.set_shader_parameter("texture_weights", Vector3.ONE)
	material.set_shader_parameter("mesh_color", Vector3.ONE)
	var actual_material_image := await render_frame(case)
	if actual_material_image == null:
		model.queue_free()
		return false
	var actual_background := actual_material_image.get_pixel(0, 0)
	assert_transparent_corners(case, target, actual_material_image, actual_background)
	var actual_surviving := count_surviving_pixels(actual_material_image, actual_background)
	var actual_fraction := float(actual_surviving) / float(SIZE * SIZE)
	print(
		"%s: isolated-material surviving=%d/%d (%.2f%%)"
		% [case.name, actual_surviving, SIZE * SIZE, actual_fraction * 100.0]
	)
	if not evidence.is_empty():
		var actual_error := actual_material_image.save_png(
			evidence.path_join("%s-actual.png" % case.name)
		)
		if actual_error != OK:
			fail("%s: cannot save isolated batch evidence: %s" % [case.name, error_string(actual_error)])
	material.set_shader_parameter("base_texture", white_texture)
	material.set_shader_parameter("second_texture", white_texture)
	material.set_shader_parameter("third_texture", mask_texture)
	material.set_shader_parameter("texture_count", 3)
	material.set_shader_parameter("projected_ground_batch", true)
	material.set_shader_parameter("mesh_color", Vector3.ONE)
	material.set_shader_parameter("texture_weights", Vector3.ONE)
	material.set_shader_parameter("transparency", 1.0)
	material.set_shader_parameter("render_flags", 3)
	material.set_shader_parameter("gx_blend", 13)
	var image := await render_frame(case)
	if image == null:
		model.queue_free()
		return false
	var background := image.get_pixel(0, 0)
	if not assert_transparent_corners(case, target, image, background):
		model.queue_free()
		return false
	if not assert_retained_interior_or_rim(case, target, mask_image, image, background):
		model.queue_free()
		return false
	var surviving := count_surviving_pixels(image, background)
	var fraction := float(surviving) / float(SIZE * SIZE)
	print(
		"%s: slot2=%d surviving=%d/%d (%.2f%%)"
		% [case.name, case.mask, surviving, SIZE * SIZE, fraction * 100.0]
	)
	if fraction < 0.01:
		fail("%s: slot-2 mask coverage %.2f%% is below 1%%" % [case.name, fraction * 100.0])
		model.queue_free()
		return false
	if not evidence.is_empty():
		var save_error := image.save_png(evidence.path_join("%s.png" % case.name))
		if save_error != OK:
			fail("%s: cannot save evidence PNG: %s" % [case.name, error_string(save_error)])
			model.queue_free()
			return false
	print("PASS: %s actual slot-2 mask keeps interior/rim, rejects corners, and has measurable coverage" % case.name)
	if case.fdid == 1248077 and case.node == 0:
		if not await assert_consecration_entry2_retains_low_alpha(case, target, material):
			model.queue_free()
			return false
	model.queue_free()
	await process_frame
	return true

func assert_consecration_entry2_retains_low_alpha(case: Dictionary, target: MeshInstance3D, material: ShaderMaterial) -> bool:
	if not material.get_shader_parameter("projected_ground_batch") or int(material.get_shader_parameter("gx_blend")) != 13:
		fail("AT-DRAW-4 Consecration fixture is not using the projected blend-7 path")
		return false
	var image := Image.create(2, 2, false, Image.FORMAT_RGBA8)
	image.fill(Color(1.0, 1.0, 1.0, ENTRY2_LOW_ALPHA_TEXEL))
	var texture := ImageTexture.create_from_image(image)
	for slot in ["base_texture", "second_texture", "third_texture"]:
		material.set_shader_parameter(slot, texture)
	material.set_shader_parameter("texture_count", 3)
	material.set_shader_parameter("texture_address", 0x6DB)
	material.set_shader_parameter("texture_weights", Vector3.ONE)
	material.set_shader_parameter("mesh_color", Vector3.ONE)
	material.set_shader_parameter("transparency", 1.0)
	material.set_shader_parameter("render_flags", 3)
	material.set_shader_parameter("gx_blend", 13)
	var rendered := await render_frame(case)
	if rendered == null:
		return false
	var background := rendered.get_pixel(0, 0)
	var actual := image_pixel_at_uv(target, rendered, Vector2(0.5, 0.5))
	var product_alpha := ENTRY2_LOW_ALPHA_TEXEL * ENTRY2_LOW_ALPHA_TEXEL * ENTRY2_LOW_ALPHA_TEXEL
	if product_alpha >= 0.125 or color_difference(actual, background) < 0.08:
		fail("AT-DRAW-4 entry-2 path discarded or hid low-alpha product %.4f at UV center: %s" % [product_alpha, actual])
		return false
	print("PASS: AT-DRAW-4 Consecration entry-2 path retains low-alpha product %.4f" % product_alpha)
	if not evidence.is_empty():
		var save_error := rendered.save_png(evidence.path_join("consecration-entry2-low-alpha.png"))
		if save_error != OK:
			fail("cannot save AT-DRAW-4 low-alpha evidence: %s" % error_string(save_error))
			return false
	return true

func render_frame(case: Dictionary) -> Image:
	await process_frame
	await RenderingServer.frame_post_draw
	await process_frame
	await RenderingServer.frame_post_draw
	var image := viewport.get_texture().get_image()
	if image == null or image.is_empty():
		fail("%s: Vulkan pixel readback failed" % case.name)
		return null
	return image

func assert_border_sampling(case: Dictionary, target: MeshInstance3D, material: ShaderMaterial) -> bool:
	var original_material_override = target.material_override
	var border_material := material.duplicate() as ShaderMaterial
	if border_material == null:
		fail("%s: cannot duplicate projected material for border test" % case.name)
		return false
	target.material_override = border_material
	border_material.set_shader_parameter("projected_ground_batch", true)
	border_material.set_shader_parameter("texture_count", 3)
	border_material.set_shader_parameter("base_texture", white_texture)
	border_material.set_shader_parameter("second_texture", white_texture)
	border_material.set_shader_parameter("third_texture", white_texture)
	border_material.set_shader_parameter("texture_matrix_1", Basis())
	border_material.set_shader_parameter("texture_matrix_2", Basis())
	border_material.set_shader_parameter("projected_uv_row_1", Vector4(0.0, 0.0, 0.0, -0.25))
	border_material.set_shader_parameter("projected_uv_row_2", Vector4(0.0, 0.0, 0.0, 0.5))
	border_material.set_shader_parameter("mesh_color", Vector3.ONE)
	border_material.set_shader_parameter("texture_weights", Vector3.ONE)
	border_material.set_shader_parameter("transparency", 1.0)
	border_material.set_shader_parameter("render_flags", 3)
	border_material.set_shader_parameter("gx_blend", 13)
	var passed := true
	for border_slot in [0, 2]:
		var address := 0
		for slot in range(3):
			var descriptor := ADDRESS_BORDER if slot == border_slot else ADDRESS_WRAP_UV
			address |= descriptor << (slot * ADDRESS_BITS_PER_SLOT)
		border_material.set_shader_parameter("texture_address", address)
		var image := await render_frame(case)
		if image == null:
			passed = false
			break
		var changed := count_surviving_pixels(image, image.get_pixel(0, 0))
		if changed != 0:
			fail("%s: border slot %d rendered %d pixels for UV outside [0, 1]" % [case.name, border_slot, changed])
			passed = false
			break
	target.material_override = original_material_override
	if passed:
		print("%s: transparent BORDER sampling passed for slots 0 and 2 outside [0, 1]" % case.name)
	return passed

func assert_mapping_is_configured(case: Dictionary, material: ShaderMaterial) -> bool:
	var first: Vector4 = material.get_shader_parameter("projected_uv_row_1")
	var second: Vector4 = material.get_shader_parameter("projected_uv_row_2")
	if first.length_squared() < 0.01 or second.length_squared() < 0.01:
		fail("%s: loader did not set the section-derived projected UV rows" % case.name)
		return false
	var first_matrix = material.get_shader_parameter("texture_matrix_1")
	var second_matrix = material.get_shader_parameter("texture_matrix_2")
	if first_matrix == null or second_matrix == null:
		fail("%s: a projected texture slot matrix is missing" % case.name)
		return false
	return true

func fit_camera(target: MeshInstance3D) -> void:
	var bounds := target.get_aabb()
	var minimum := Vector3(INF, INF, INF)
	var maximum := Vector3(-INF, -INF, -INF)
	for x in [bounds.position.x, bounds.end.x]:
		for y in [bounds.position.y, bounds.end.y]:
			for z in [bounds.position.z, bounds.end.z]:
				var point := target.global_transform * Vector3(x, y, z)
				minimum = minimum.min(point)
				maximum = maximum.max(point)
	var center := (minimum + maximum) * 0.5
	var span := maxf(maxf(maximum.x - minimum.x, maximum.z - minimum.z), 0.1)
	camera.size = span * 1.12
	camera.look_at_from_position(center + Vector3.UP * span * 2.0, center, Vector3.FORWARD)

func image_pixel_at_uv(target: MeshInstance3D, image: Image, uv: Vector2) -> Color:
	var world_position := target.global_transform * position_at_uv(target, uv)
	var pixel := camera.unproject_position(world_position)
	var x := clampi(floori(pixel.x), 0, SIZE - 1)
	var y := clampi(floori(pixel.y), 0, SIZE - 1)
	return image.get_pixel(x, y)

func position_at_uv(target: MeshInstance3D, uv: Vector2) -> Vector3:
	var arrays := target.mesh.surface_get_arrays(0)
	var positions: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
	var uvs: PackedVector2Array = arrays[Mesh.ARRAY_TEX_UV]
	var origin_uv := uvs[0]
	var first_uv := uvs[1] - origin_uv
	var second_uv := uvs[2] - origin_uv
	var delta := uv - origin_uv
	var determinant := first_uv.x * second_uv.y - second_uv.x * first_uv.y
	var first_weight := (delta.x * second_uv.y - second_uv.x * delta.y) / determinant
	var second_weight := (first_uv.x * delta.y - delta.x * first_uv.y) / determinant
	return positions[0] + (positions[1] - positions[0]) * first_weight + (positions[2] - positions[0]) * second_weight

func assert_transparent_corners(case: Dictionary, target: MeshInstance3D, image: Image, background: Color) -> bool:
	for uv in CORNER_UVS:
		var actual := image_pixel_at_uv(target, image, uv)
		if color_difference(actual, background) > 0.08:
			fail("%s: projected UV corner %s was not transparent: %s" % [case.name, uv, actual])
			return false
	return true

func assert_retained_interior_or_rim(case: Dictionary, target: MeshInstance3D, mask: Image, image: Image, background: Color) -> bool:
	mask.convert(Image.FORMAT_RGBA8)
	var center_uv := Vector2(0.5, 0.5)
	var center_alpha := mask.get_pixel(int(mask.get_width() / 2), int(mask.get_height() / 2)).a
	var sample_uv := center_uv
	if center_alpha < MASK_SAMPLE_MIN_ALPHA:
		var best_alpha := 0.0
		for y in range(int(mask.get_height() * 0.05), int(mask.get_height() * 0.95), 2):
			for x in range(int(mask.get_width() * 0.05), int(mask.get_width() * 0.95), 2):
				var candidate := Vector2((float(x) + 0.5) / mask.get_width(), (float(y) + 0.5) / mask.get_height())
				var distance := candidate.distance_to(center_uv)
				if distance < 0.25 or distance > 0.45:
					continue
				var alpha := mask.get_pixel(x, y).a
				if alpha > best_alpha:
					best_alpha = alpha
					sample_uv = candidate
		if best_alpha < MASK_SAMPLE_MIN_ALPHA:
			fail("%s: slot-2 mask has no retained center or rim texel" % case.name)
			return false
	var actual := image_pixel_at_uv(target, image, sample_uv)
	if color_difference(actual, background) < 0.08:
		fail("%s: projected mask did not retain center/rim UV %s (alpha %.3f, pixel %s)" % [case.name, sample_uv, center_alpha, actual])
		return false
	return true

func count_surviving_pixels(image: Image, background: Color) -> int:
	var surviving := 0
	for y in SIZE:
		for x in SIZE:
			if color_difference(image.get_pixel(x, y), background) > 0.08:
				surviving += 1
	return surviving

func color_difference(first: Color, second: Color) -> float:
	return maxf(maxf(absf(first.r - second.r), absf(first.g - second.g)), maxf(absf(first.b - second.b), absf(first.a - second.a)))
