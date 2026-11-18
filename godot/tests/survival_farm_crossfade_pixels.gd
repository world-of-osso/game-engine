extends "res://tests/m2_blend_pixels.gd"

# An incoming opaque batch is closer to the camera but draws first. Its depth
# must not hide the outgoing material when the new batch is almost invisible.
const OUTGOING := Color(0.8, 0.2, 0.1)
const INCOMING := Color(0.1, 0.3, 0.8)

func layer(color: Color, height: float, priority: int) -> Node3D:
	var result: Dictionary = loader.load_m2(FIXTURE + "/models/quad.m2")
	assert(result.has("node") and result.missing_texture_fdids.is_empty(), str(result))
	var model: Node3D = result.node
	var mesh := model.get_node("Batch0") as MeshInstance3D
	var material := mesh.get_active_material(0) as ShaderMaterial
	var image := Image.create(1, 1, false, Image.FORMAT_RGBA8)
	image.fill(color)
	material.set_shader_parameter("base_texture", ImageTexture.create_from_image(image))
	material.render_priority = priority
	model.position.y = height
	viewport.add_child(model)
	return model

func run_cases() -> void:
	loader = ClassDB.instantiate("WowAssetLoader")
	make_viewport()
	add_background()
	assert(prepare_fixture(7, 0x10, 1, 0))
	var old: Object = ClassDB.instantiate("WowSceneryFadeProbe")
	var next: Object = ClassDB.instantiate("WowSceneryFadeProbe")
	var outgoing := layer(OUTGOING, 0.0, 0)
	var incoming := layer(INCOMING, 0.1, -1)
	old.track(outgoing)
	next.track(incoming)
	next.set_crossfade_opacity(0.0)
	var passed := await assert_pixel("before crossfade", OUTGOING)
	for weight: float in [0.008, 0.5]:
		old.set_crossfade_opacity(1.0 - weight)
		next.set_crossfade_opacity(weight)
		var under := linear(INCOMING) * weight + linear(BACKGROUND) * (1.0 - weight)
		var composed := linear(OUTGOING) * (1.0 - weight) + under * weight
		passed = await assert_pixel("both farm layers at %.3f" % weight, encoded(composed)) and passed
	old.set_crossfade_opacity(0.0)
	next.set_crossfade_opacity(1.0)
	passed = await assert_pixel("after crossfade", INCOMING) and passed
	outgoing.free()
	incoming.free()
	cleanup()
	quit(0 if passed else 1)
