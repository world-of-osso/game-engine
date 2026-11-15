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
# AT-DRAW-7 §4: slot 0 BORDER, slot 1 WRAP on both axes, slot 2 BORDER.
const CONSECRATION_TEXTURE_ADDRESS := ADDRESS_BORDER | (ADDRESS_WRAP_UV << ADDRESS_BITS_PER_SLOT) | (ADDRESS_BORDER << (2 * ADDRESS_BITS_PER_SLOT))
# Probe coordinates inside the disc, away from the slot borders and the slot-1 wrap seam.
const PROBE_UVS := [Vector2(0.3, 0.3), Vector2(0.7, 0.35), Vector2(0.4, 0.75), Vector2(0.62, 0.6)]
# A readback channel of the UV-coded texture against its coordinate: 8-bit, bilinear.
const UV_READBACK_TOLERANCE := 0.02
# AT-DRAW-7 §2 rotation keys of batch 0's transforms, at a global time on each key:
# [global ms, slot, stored quaternion (x, y, z, w), constant XY scale].
const SLOT_TRANSFORM_KEYS := [
	[64383, 0, Quaternion(0.0, 0.0, -0.7068843842, 0.7073290944), Vector2.ONE],
	[74027, 1, Quaternion(0.0, 0.0, 0.7071065903, 0.7071069479), Vector2(1.5, 1.5)],
]
# Linear-light tolerance of the blend checks; one 8-bit sRGB step near 0.8 is about 0.004.
const BLEND_TOLERANCE := 0.008
const BLEND_GROUND := Color(0.8, 0.8, 0.8)
const CASES := [
	{"name": "consecration", "fdid": 1248077, "node": 0, "mask": 1248079},
	{"name": "death_and_decay_batch_0", "fdid": 1522961, "node": 1, "mask": 1603903},
	{"name": "death_and_decay_batch_1", "fdid": 1522961, "node": 2, "mask": 1612964},
]

var loader: Object
var viewport: SubViewport
var environment: Environment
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
	environment = Environment.new()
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
	var loaded_address := int(material.get_shader_parameter("texture_address"))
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
		if loaded_address != CONSECRATION_TEXTURE_ADDRESS:
			fail("AT-DRAW-7 §4: Consecration slot addresses %o, expected %o" % [loaded_address, CONSECRATION_TEXTURE_ADDRESS])
			model.queue_free()
			return false
		print("PASS: AT-DRAW-7 §4 slot addresses BORDER / WRAP / BORDER")
		if not await assert_consecration_receiver_contract(case, model, target, material):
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

# AT-DRAW-7 §1, §2 and §5 against the loaded Consecration batch 0, its real blend-7 variant
# and its model's material animation.
func assert_consecration_receiver_contract(case: Dictionary, model: Node3D, target: MeshInstance3D, material: ShaderMaterial) -> bool:
	material.set_shader_parameter("texture_address", CONSECRATION_TEXTURE_ADDRESS)
	material.set_shader_parameter("texture_matrix_1", Basis.IDENTITY)
	material.set_shader_parameter("texture_matrix_2", Basis.IDENTITY)
	material.set_shader_parameter("mesh_color", Vector3.ONE)
	material.set_shader_parameter("transparency", 1.0)
	if not assert_rows_reconstruct_section_uvs(target, material):
		return false
	if not await assert_rendered_projection(case, target, material):
		return false
	if not await assert_slot_transforms(case, model, target, material):
		return false
	if not await assert_blend_attenuation(case, target, material):
		return false
	print("PASS: AT-DRAW-7 projection, slot transforms and blend-7 attenuation")
	return true

# §1: the projector solves the section's authored UVs from its transformed positions. The
# receivers share that transform, so in the batch's local frame the rows must return every
# section vertex's own UV: no radius normalisation, axis swap or extra scale.
func assert_rows_reconstruct_section_uvs(target: MeshInstance3D, material: ShaderMaterial) -> bool:
	var arrays := target.mesh.surface_get_arrays(0)
	var positions: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
	var uvs: PackedVector2Array = arrays[Mesh.ARRAY_TEX_UV]
	var first: Vector4 = material.get_shader_parameter("projected_uv_row_1")
	var second: Vector4 = material.get_shader_parameter("projected_uv_row_2")
	for index in positions.size():
		var point := Vector4(positions[index].x, positions[index].y, positions[index].z, 1.0)
		var projected := Vector2(first.dot(point), second.dot(point))
		if projected.distance_to(uvs[index]) > 1.0e-3:
			fail("AT-DRAW-7 §1: section vertex %d projects to %s, authored UV %s" % [index, projected, uvs[index]])
			return false
	print("PASS: AT-DRAW-7 §1 rows return the authored UV of all %d section vertices" % positions.size())
	return true

# §1 and §2 on the GPU: slot 2 samples TEXCOORD4 = (u, v) untransformed, so a UV-coded slot 2
# reads back each probe's own coordinate where the authored quad puts it.
func assert_rendered_projection(case: Dictionary, target: MeshInstance3D, material: ShaderMaterial) -> bool:
	bind_slots(material, white_texture, quarter_texture(), uv_texture())
	var image := await render_frame(case)
	if image == null:
		return false
	for uv in PROBE_UVS:
		if not assert_reads_uv("AT-DRAW-7 §1 slot 2 at UV %s" % uv, image_pixel_at_uv(target, image, uv), uv):
			return false
	print("PASS: AT-DRAW-7 §1 rendered slot 2 reads back the authored UV at %d probes" % PROBE_UVS.size())
	return true

# §2: the texture-matrix updater pivots on (0.5, 0.5): F(g) = c + R diag(s) (g - c), with
# R the stored Z quaternion's XY block. At a global time on a rotation key the model's own
# material animation must bind exactly that F, and the shader must sample the slot through it.
func assert_slot_transforms(case: Dictionary, model: Node3D, target: MeshInstance3D, material: ShaderMaterial) -> bool:
	var clock := root.get_node_or_null("M2MaterialClock")
	var animation := model.get_node_or_null("M2MaterialAnimation")
	if clock == null or animation == null:
		fail("AT-DRAW-7 §2: the material clock or the model's material animation is absent")
		return false
	for key in SLOT_TRANSFORM_KEYS:
		var delta: float = float(key[0]) - float(clock.call("elapsed_time_ms"))
		if delta < 0.0 or not clock.call("advance_time_ms", delta):
			fail("AT-DRAW-7 §2: material clock is past %d ms" % key[0])
			return false
		animation.call("sample_materials")
		var slot: int = key[1]
		var matrix: Basis = material.get_shader_parameter("texture_matrix_%d" % (slot + 1))
		for g in PROBE_UVS:
			var expected := pivoted_transform(key[2], key[3], g)
			var bound := matrix * Vector3(g.x, g.y, 1.0)
			if Vector2(bound.x, bound.y).distance_to(expected) > 1.0e-3:
				fail("AT-DRAW-7 §2: slot %d at %d ms maps %s to %s, expected %s" % [slot, key[0], g, Vector2(bound.x, bound.y), expected])
				return false
		material.set_shader_parameter("mesh_color", Vector3.ONE)
		material.set_shader_parameter("transparency", 1.0)
		if slot == 0:
			bind_slots(material, uv_texture(), white_texture, quarter_texture())
		else:
			bind_slots(material, white_texture, uv_texture(), quarter_texture())
		var image := await render_frame(case)
		if image == null:
			return false
		for g in PROBE_UVS:
			# Both keys keep every probe inside the unit square, clear of borders and wrap seams.
			var expected := pivoted_transform(key[2], key[3], g)
			if not assert_reads_uv("AT-DRAW-7 §2 slot %d at %d ms, UV %s" % [slot, key[0], g], image_pixel_at_uv(target, image, g), expected):
				return false
		print("PASS: AT-DRAW-7 §2 slot %d at %d ms binds and samples c + R diag%s (g - c)" % [slot, key[0], key[3]])
	material.set_shader_parameter("texture_matrix_1", Basis.IDENTITY)
	material.set_shader_parameter("texture_matrix_2", Basis.IDENTITY)
	return true

# §5: blend 7 is ONE / INV_SRC_ALPHA on RGB, so over ground G the batch writes
# Q.rgb + G (1 - Q.a), with Q = h (X, A0) and A0 = 4 T0.a T1.a T2.a, clamped to 1 by the
# attachment. Black texels (X = 0) leave pure attenuation, which must survive any A0 > 0.
# The port blends in linear light; the expectations are linear.
func assert_blend_attenuation(case: Dictionary, target: MeshInstance3D, material: ShaderMaterial) -> bool:
	environment.background_color = BLEND_GROUND
	var ground := BLEND_GROUND.srgb_to_linear().r
	var opaque := Color8(255, 255, 255, 255)
	var quarter := Color8(64, 64, 64, 64)
	var half := Color8(128, 128, 128, 128)
	# [label, T0, T1, T2, h, X (authored), A0]
	var cases := [
		["low A0 still attenuates", Color8(0, 0, 0, 255), Color8(0, 0, 0, 64), Color8(0, 0, 0, 16), 1.0],
		["A0 near one half", Color8(0, 0, 0, 255), Color8(0, 0, 0, 64), Color8(0, 0, 0, 128), 1.0],
		["A0 = 4 clamps to full attenuation", Color8(0, 0, 0, 255), Color8(0, 0, 0, 255), Color8(0, 0, 0, 255), 1.0],
		["h scales the attenuation", Color8(0, 0, 0, 255), Color8(0, 0, 0, 64), Color8(0, 0, 0, 128), 0.5],
		["the source factor is ONE", opaque, quarter, half, 1.0],
	]
	var passed := true
	for entry in cases:
		var t0: Color = entry[1]
		var t1: Color = entry[2]
		var t2: Color = entry[3]
		var h: float = entry[4]
		bind_slots(material, texture_of(t0), texture_of(t1), texture_of(t2))
		material.set_shader_parameter("transparency", h)
		var x := clampf(4.0 * t0.r * t1.r * t2.r, 0.0, 1.0)
		var a0 := clampf(4.0 * t0.a * t1.a * t2.a, 0.0, 1.0)
		var expected := Color(x, x, x).srgb_to_linear().r * h + ground * (1.0 - h * a0)
		var image := await render_frame(case)
		if image == null:
			passed = false
			break
		var actual := image_pixel_at_uv(target, image, Vector2(0.5, 0.5)).srgb_to_linear()
		# The UNORM gamma-space blend of the reference renderer, for comparison only.
		var gamma_blend := x * h + BLEND_GROUND.r * (1.0 - h * a0)
		print(
			"blend case '%s': A0=%.4f h=%.2f actual linear=%.4f expected linear=%.4f; gamma-space blend would read %.4f sRGB vs %.4f"
			% [entry[0], a0, h, actual.r, expected, gamma_blend, Color(actual.r, actual.r, actual.r).linear_to_srgb().r]
		)
		if absf(actual.r - expected) > BLEND_TOLERANCE or absf(actual.g - expected) > BLEND_TOLERANCE or absf(actual.b - expected) > BLEND_TOLERANCE:
			fail("AT-DRAW-7 §5 %s: expected linear %.4f, got %s" % [entry[0], expected, actual])
			passed = false
			break
	environment.background_color = BACKGROUND
	material.set_shader_parameter("transparency", 1.0)
	if passed:
		print("PASS: AT-DRAW-7 §5 blend 7 writes Q.rgb + G (1 - h A0) with A0 unclipped below 1")
	return passed

func pivoted_transform(rotation: Quaternion, scale: Vector2, g: Vector2) -> Vector2:
	var z := rotation.z
	var w := rotation.w
	var scaled := (g - Vector2(0.5, 0.5)) * scale
	return Vector2(0.5, 0.5) + Vector2(
		(1.0 - 2.0 * z * z) * scaled.x - 2.0 * z * w * scaled.y,
		2.0 * z * w * scaled.x + (1.0 - 2.0 * z * z) * scaled.y
	)

func bind_slots(material: ShaderMaterial, first: Texture2D, second: Texture2D, third: Texture2D) -> void:
	material.set_shader_parameter("base_texture", first)
	material.set_shader_parameter("second_texture", second)
	material.set_shader_parameter("third_texture", third)

func texture_of(color: Color) -> ImageTexture:
	var image := Image.create(2, 2, false, Image.FORMAT_RGBA8)
	image.fill(color)
	return ImageTexture.create_from_image(image)

# 64/255 in every channel: with a white slot, 4 T0 T1 T2 returns the third slot within 0.4%.
func quarter_texture() -> ImageTexture:
	return texture_of(Color8(64, 64, 64, 64))

# Red and green carry the texel's own (u, v); alpha is opaque.
func uv_texture() -> ImageTexture:
	const UV_SIZE := 256
	var image := Image.create(UV_SIZE, UV_SIZE, false, Image.FORMAT_RGBA8)
	for y in UV_SIZE:
		for x in UV_SIZE:
			image.set_pixel(x, y, Color((x + 0.5) / UV_SIZE, (y + 0.5) / UV_SIZE, 0.0, 1.0))
	return ImageTexture.create_from_image(image)

func assert_reads_uv(label: String, actual: Color, expected: Vector2) -> bool:
	if absf(actual.r - expected.x) > UV_READBACK_TOLERANCE or absf(actual.g - expected.y) > UV_READBACK_TOLERANCE:
		fail("%s: read back (%.3f, %.3f), expected (%.3f, %.3f)" % [label, actual.r, actual.g, expected.x, expected.y])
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
