extends SceneTree

# Run in a cage with -- --screen login against an owned loopback server.
# Each fixture account has one male warrior with the first authored Face choice.
# Set GODOT_TEST_SERVER, FACE_BONE_ACCOUNT, FACE_BONE_PASSWORD and FACE_BONE_RACE.
const CASES := {
	"human": {"character": "Facehuman", "choice": 20, "joint": 52, "offset": Vector3(0, 0, -0.00606950)},
	"tauren": {"character": "Facetauren", "choice": 1074, "joint": 65, "offset": Vector3(0, 0, -0.01124536)},
}
const OFFSET_TOLERANCE := 0.000002
const WAIT_MS := 90000
var client: Node


func _initialize() -> void:
	call_deferred("run")


func run() -> void:
	var server := OS.get_environment("GODOT_TEST_SERVER")
	var port := server.trim_prefix("127.0.0.1:")
	var account := OS.get_environment("FACE_BONE_ACCOUNT")
	var password := OS.get_environment("FACE_BONE_PASSWORD")
	var race := OS.get_environment("FACE_BONE_RACE")
	var port_number := port.to_int()
	var private_endpoint := server.begins_with("127.0.0.1:") and port.is_valid_int()
	if not private_endpoint or port_number < 1 or port_number > 65535 or port_number == 5000:
		fail("Use a private loopback server, never port 5000")
		return
	if not CASES.has(race) or not account.begins_with("fb_") or password.is_empty():
		fail("Provide a Human or Tauren fixture account and password")
		return
	var sample: Dictionary = CASES[race]
	root.size = Vector2i(1280, 720)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var error: String = client.connect_account(server, account, password, false)
	if not error.is_empty():
		fail(error)
		return
	var enter := await wait_for_roster(sample.character)
	if enter == null or not verify_pose("roster", sample, "CharacterSelectScene/SelectedCharacter"):
		return
	enter.pressed.emit()
	if not await wait_for_world(sample):
		return
	client.queue_free()
	await process_frame
	print("ALL_CASES_DONE 2/2")
	quit(0)


func wait_for_roster(character: String) -> Button:
	var deadline := Time.get_ticks_msec() + WAIT_MS
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var ui := client.get_node_or_null("CharacterSelectUI")
		if ui == null or client.account_state().character_count != 1:
			continue
		var name_label := ui.find_child("CharSelectCharacterName", true, false) as Label
		var enter := ui.find_child("EnterWorld", true, false) as Button
		if name_label == null or name_label.text != character:
			continue
		if enter != null and enter.is_visible_in_tree() and not enter.disabled:
			return enter
	fail("Roster did not reveal the selected fixture character: " + character)
	return null


func wait_for_world(sample: Dictionary) -> bool:
	var path := "WorldUnits/%s/PlayerModel" % sample.character
	var deadline := Time.get_ticks_msec() + WAIT_MS
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var state: Dictionary = client.account_state()
		if state.screen != "InWorld" or not state.connected or not state.world_attached:
			continue
		if state.selected_character_name == sample.character and client.has_node(path):
			return verify_pose("world", sample, path)
	return fail("World did not attach the selected fixture model: " + path)


func verify_pose(stage: String, sample: Dictionary, path: String) -> bool:
	var skeleton := client.get_node_or_null(path + "/Skeleton3D") as Skeleton3D
	var joint: int = sample.joint
	if skeleton == null or not skeleton.is_visible_in_tree() or skeleton.get_bone_count() <= joint:
		return fail("No visible rig for %s in %s" % [sample.character, stage])
	var parent := skeleton.get_bone_parent(joint)
	if parent < 0:
		return fail("Expected a facial joint with a parent in " + stage)
	var parent_inverse := skeleton.get_bone_global_pose(parent).affine_inverse()
	var local := parent_inverse * skeleton.get_bone_global_pose(joint)
	var offset := local.origin - skeleton.get_bone_pose(joint).origin
	print("FACE_CHOICE %s %s choice=%d joint=%d offset=%s" % [stage, sample.character, sample.choice, joint, offset])
	if offset.distance_to(sample.offset) > OFFSET_TOLERANCE:
		return fail("Wrong facial-joint transform in " + stage)
	return true


func fail(message: String) -> bool:
	push_error(message)
	if is_instance_valid(client):
		client.queue_free()
	quit(1)
	return false
