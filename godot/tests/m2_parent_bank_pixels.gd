extends SceneTree

# A/B on the same assets and camera, with a real inherited Death request.
# SKPD_ASSETS holds private flat copies of the Retail model/skin/skeleton/texture files.
# The upright orc uses its authored NPC appearance (display 92190).
const SIZE := Vector2i(1920, 1080)
const MODELS := [[1738454, [0, 0, 0], 0], [1029309, [1030938, 1030938, 1030938], 0], [1968587, [], 92190]]

func _initialize() -> void:
	call_deferred("run_fixture")

func fail(message: String) -> void:
	push_error("SKPD_FAIL " + message)
	quit(1)

func capture(path: String) -> bool:
	for frame in 32:
		await process_frame
	await RenderingServer.frame_post_draw
	var image := root.get_texture().get_image()
	return image.get_size() == SIZE and image.save_png(path) == OK

func palette(skeleton: Skeleton3D) -> Array[Transform3D]:
	skeleton.force_update_all_bone_transforms()
	var result: Array[Transform3D] = []
	for bone in skeleton.get_bone_count():
		result.append(skeleton.get_bone_global_pose(bone))
	return result

func same_pose(before: Array[Transform3D], after: Array[Transform3D]) -> bool:
	for index in before.size():
		if not before[index].is_equal_approx(after[index]):
			return false
	return true

func check_attachment(skeleton: Skeleton3D) -> bool:
	var attachments: PackedFloat32Array = skeleton.get_meta("m2_attachments", PackedFloat32Array())
	if attachments.is_empty():
		return true
	var bone := int(attachments[1])
	var offset := Vector3(attachments[2], attachments[3], attachments[4])
	var attachment := BoneAttachment3D.new()
	skeleton.add_child(attachment)
	attachment.bone_idx = bone
	var point := Node3D.new()
	attachment.add_child(point)
	point.position = offset
	skeleton.force_update_all_bone_transforms()
	attachment.on_skeleton_update()
	var expected := skeleton.global_transform * skeleton.get_bone_global_pose(bone) * offset
	var equal := point.global_position.is_equal_approx(expected)
	attachment.free()
	return equal

func check_transition(player: Node, skeleton: Skeleton3D) -> bool:
	var corpse := palette(skeleton)
	if not check_attachment(skeleton):
		fail("parent palette attachment is not aligned")
		return false
	if not player.play_animation(0, true) or not same_pose(corpse, palette(skeleton)):
		fail("parent to child at zero elapsed changed the native palette")
		return false
	var half: float = player.animation_trace().blend_duration_ms / 2.0
	if not player.advance_time_ms(half):
		fail("child transition did not advance")
		return false
	var mixed := palette(skeleton)
	if same_pose(corpse, mixed) or not check_attachment(skeleton):
		fail("cross-bank palette did not move or attachment is not aligned")
		return false
	if not player.play_animation(1, false) or not same_pose(mixed, palette(skeleton)):
		fail("interruption changed the native palette")
		return false
	print("SKPD_NATIVE_TRANSITION bone_count=", skeleton.get_bone_count(), " weight=", player.animation_trace().incoming_weight)
	if not player.advance_time_ms(4000.0) or not player.play_animation(0, true):
		fail("could not return to child playback")
		return false
	var duration: float = player.animation_trace().blend_duration_ms
	if not player.advance_time_ms(duration):
		fail("return to child did not finish")
		return false
	var restored := palette(skeleton)
	# Clearing the previous full palette must not change the settled child clip.
	# At the same clock the ordinary writer reapplies any authored child overrides.
	skeleton.clear_bones_global_pose_override()
	if not player.advance_time_ms(0.0) or not same_pose(restored, palette(skeleton)):
		fail("parent override remained after the return to the child bank")
		return false
	print("SKPD_CHILD_RESTORED bone_count=", skeleton.get_bone_count(), " attachments=", skeleton.get_meta("m2_attachments", PackedFloat32Array()).size() / 5)
	return true

func load_model(loader: RefCounted, assets: String, entry: Array) -> Dictionary:
	if entry[2] != 0:
		return loader.load_creature_display(entry[2])
	return loader.load_m2_with_skin_fdids(assets.path_join("models/%d.m2" % entry[0]), PackedInt64Array(entry[1]))

func run_fixture() -> void:
	var output := OS.get_environment("SKPD_OUTPUT")
	var phase := OS.get_environment("SKPD_PHASE")
	var assets := OS.get_environment("SKPD_ASSETS")
	if output.is_empty() or assets.is_empty() or not phase in ["before", "after"]:
		fail("missing fixture environment")
		return
	root.size = SIZE
	var client: Node = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	for attempt in 600:
		if client.get_node_or_null("M2Debug") != null:
			break
		await create_timer(0.1).timeout
	var stage := client.get_node_or_null("M2Debug")
	if stage == null:
		fail("m2debug did not open")
		return
	stage.set_process(false)
	var reference := stage.get_node("M2DebugReferenceModel")
	stage.remove_child(reference)
	reference.queue_free()
	var loader: RefCounted = ClassDB.instantiate("WowAssetLoader")
	var camera := stage.get_node("Camera") as Camera3D
	camera.fov = 22.0
	for entry in MODELS:
		var fdid: int = entry[0]
		var loaded := load_model(loader, assets, entry)
		if loaded.has("error") or not loaded.get("missing_texture_fdids", []).is_empty():
			fail("model %d: %s" % [fdid, loaded])
			return
		var model := loaded.node as Node3D
		stage.add_child(model)
		var player: Node = model.find_children("M2Animation", "", true, false)[0]
		player.set_process(false)
		var model_root := player.get_parent()
		var skeleton := model_root.get_node("Skeleton3D") as Skeleton3D
		var bounds: AABB = model_root.get_meta("m2_bounds")
		var focus := bounds.get_center()
		var radius := maxf(bounds.size.length() * 0.5, 1.0)
		camera.look_at_from_position(focus + Vector3(1.4, 0.7, 1.8).normalized() * radius * 3.0, focus)
		if not player.play_animation(0, true) or not player.advance_time_ms(500.0):
			fail("stand failed for %d" % fdid)
			return
		if not await capture(output.path_join("%d-%s-stand.png" % [fdid, phase])):
			fail("stand capture failed")
			return
		var ids: PackedInt32Array = player.base_animation_ids()
		if ids.has(1) != (phase == "after"):
			fail("unexpected Death availability for %d: %s" % [fdid, ids])
			return
		if phase == "after":
			var stand := palette(skeleton)
			if not player.play_animation(1, false) or not same_pose(stand, palette(skeleton)):
				fail("child to parent at zero elapsed changed native palette for %d" % fdid)
				return
		if not player.advance_time_ms(4000.0):
			fail("clip advance failed for %d" % fdid)
			return
		if not await capture(output.path_join("%d-%s-death-request.png" % [fdid, phase])):
			fail("death capture failed")
			return
		print("SKPD_CAPTURE fdid=", fdid, " phase=", phase, " death_available=", ids.has(1), " trace=", player.animation_trace())
		if phase == "after" and not check_transition(player, skeleton):
			return
		stage.remove_child(model)
		model.queue_free()
		await process_frame
	print("PASS SKPD ", phase)
	quit(0)
