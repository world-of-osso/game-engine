extends SceneTree

# Offline: --screen charcreate. Set GODOT_FACE_BONE_PROOF to save full frames.
const RACES := [
	{"name": "human", "id": 1, "category": 2, "option": 10, "bone": 52,
		"choices": [20, 21, 20], "offsets": [Vector3(0, 0, -0.00606950), Vector3(0, 0, 0.00309192)],
		"appearance": {3: {890: 9917, 463: 4126, 6338: 45086}, 23: {8789: 56651},
			2: {9: 4, 11: 4989, 12: 64, 888: 9906, 13: 76, 889: 9913, 525: 5057}}},
	{"name": "tauren", "id": 6, "category": 18, "option": 378, "bone": 65,
		"choices": [1074, 1075, 1074], "offsets": [Vector3(0, 0, -0.01124536), Vector3(-0.00653052, -0.00826144, 0.01087242)],
		"appearance": {5: {663: 7349, 669: 7383},
			19: {646: 7274, 667: 7373, 657: 7328, 661: 7343, 653: 7316, 803: 9017, 6348: 45126},
			18: {68: 1045, 71: 1089, 72: 1100, 672: 7426, 671: 7409, 73: 1107}}},
]
var client: Node
var ui: Node
var camera: Camera3D
var output: String
var mismatches := 0
const OFFSET_TOLERANCE := 0.000002


func _initialize() -> void:
	call_deferred("run")


func run() -> void:
	output = OS.get_environment("GODOT_FACE_BONE_PROOF")
	root.size = Vector2i(1280, 720)
	node_added.connect(pause_new_preview)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	if not await wait_for_creation():
		fail("Missing native creation screen, character or camera")
		return
	var error: String = client.preview_world_skin(true)
	if not error.is_empty():
		fail(error)
		return
	for race in RACES:
		if not await verify_race(race):
			return
	client.queue_free()
	await process_frame
	print("ALL_CASES_DONE %d/%d mismatches=%d" % [RACES.size(), RACES.size(), mismatches])
	quit(1 if mismatches else 0)


func pause_new_preview(node: Node) -> void:
	# Freeze the new actor before its first idle tick so both binaries show the same phase.
	if node.name == &"M2Animation" and node.get_parent().name == &"CreationCharacter":
		node.set_paused(true)


func verify_race(race: Dictionary) -> bool:
	if not await press("Race_%d" % race.id) or not await press("Class_1"):
		return false
	if not await press("CharCreateNext") or not await set_fixed_appearance(race):
		return false
	if not await press("Category_%d" % race.category):
		return false
	await create_timer(1.25).timeout
	var close := camera.transform
	for index in range(race.choices.size()):
		if not await verify_choice(race, index, close):
			return false
	return await press("CharCreateBack")


func set_fixed_appearance(race: Dictionary) -> bool:
	# Clicking a race randomizes its draft. Pin the other visible options in both runs.
	for category: int in race.appearance:
		if not await press("Category_%d" % category):
			return false
		if category == 19:
			var flower := ui.find_child("OptionCheck_801_Mark", true, false) as Control
			if flower != null and flower.is_visible_in_tree():
				if not await press("OptionCheck_801"):
					return false
		var options: Dictionary = race.appearance[category]
		for option: int in options:
			if not await choose(option, options[option]):
				return false
	return true


func choose(option: int, choice: int) -> bool:
	if not await press("OptionToggle_%d" % option):
		return false
	return await press("OptionChoice_%d_%d" % [option, choice])


func verify_choice(race: Dictionary, index: int, close: Transform3D) -> bool:
	var choice: int = race.choices[index]
	if not await choose(race.option, choice):
		return false
	if not camera.transform.is_equal_approx(close):
		return fail("Face choice moved the selected category camera")
	var actor := client.get_node("CharacterCreateScene/CreationCharacter")
	var skeleton := actor.get_node("Skeleton3D") as Skeleton3D
	var animation := actor.get_node("M2Animation")
	var notice := ui.find_child("CustomizationSupportNotice", true, false) as Control
	var partial := notice != null and notice.is_visible_in_tree()
	var expected: Vector3 = race.offsets[index % 2]
	var offset := local_offset(skeleton, race.bone)
	print("FACE_CHOICE %s %d camera=%s partial=%s phase=%s offset=%s" % [race.name, choice, close.origin, partial, animation.animation_phase(), offset])
	if partial or offset.distance_to(expected) > OFFSET_TOLERANCE:
		mismatches += 1
	if index < 2 and not await save_view("%s-%d" % [race.name, choice]):
		return false
	# An animation write must preserve the offset, not reset the joint to the plain pose.
	animation.set_paused(false)
	if not animation.advance_time_ms(250.0):
		return fail("Could not advance the preview animation")
	animation.set_paused(true)
	if local_offset(skeleton, race.bone).distance_to(expected) > OFFSET_TOLERANCE:
		mismatches += 1
	return true


func local_offset(skeleton: Skeleton3D, bone: int) -> Vector3:
	var parent := skeleton.get_bone_parent(bone)
	var current := skeleton.get_bone_global_pose(parent).affine_inverse() * skeleton.get_bone_global_pose(bone)
	return current.origin - skeleton.get_bone_pose(bone).origin


func wait_for_creation() -> bool:
	var deadline := Time.get_ticks_msec() + 90000
	while Time.get_ticks_msec() < deadline:
		await process_frame
		ui = client.get_node_or_null("CharacterCreateUI")
		camera = client.get_node_or_null("CharacterCreateScene/Camera")
		if ui != null and camera != null and client.has_node("CharacterCreateScene/CreationCharacter"):
			return true
	return false


func press(name: String) -> bool:
	var button := ui.find_child(name, true, false) as Button
	if button == null or not button.is_visible_in_tree() or button.disabled:
		return fail("Missing enabled control " + name)
	button.pressed.emit()
	await process_frame
	await process_frame
	return true


func save_view(name: String) -> bool:
	if output.is_empty():
		return true
	await RenderingServer.frame_post_draw
	var image := root.get_texture().get_image()
	if image == null or image.is_empty() or image.save_png(output.path_join(name + ".png")) != OK:
		return fail("Could not capture " + name)
	return true


func fail(message: String) -> bool:
	push_error(message)
	client.queue_free()
	quit(1)
	return false
