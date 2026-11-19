extends SceneTree

# Offline, --screen charcreate-customize. Set GODOT_CHARCREATE_PROOF to capture full frames.
const RACES := [
	{"name": "human", "id": 1, "hair": 11, "style": 55, "face": 10},
	{"name": "tauren", "id": 6, "hair": 671, "style": 7416, "face": 378},
]
var client: Node
var ui: Node
var camera: Camera3D
var output: String
var categories: Dictionary
var options: Dictionary


func _initialize() -> void:
	call_deferred("run")


func run() -> void:
	output = OS.get_environment("GODOT_CHARCREATE_PROOF")
	root.size = Vector2i(1280, 720)
	if not output.is_empty() and DisplayServer.get_name() == "headless":
		quit(1)
		return
	categories = read_table("ChrCustomizationCategory")
	options = read_table("ChrCustomizationOption")
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	if not await wait_for_creation():
		fail("Missing native creation screen, character or camera")
		return
	var error: String = client.preview_world_skin(true)
	if not error.is_empty():
		fail(error)
		return
	var done := 0
	for race in RACES:
		if not await verify_race(race):
			return
		done += 1
	client.queue_free()
	await process_frame
	print("ALL_CASES_DONE %d/%d" % [done, RACES.size()])
	quit(0)


func verify_race(race: Dictionary) -> bool:
	if not await press("CharCreateBack") or not await press("Race_%d" % race.id):
		return false
	await settle()
	var body := camera.transform
	if not await save_view(race.name + "-body"):
		return false
	var category: String = options[str(race.hair)].ChrCustomizationCategoryID
	if category != options[str(race.face)].ChrCustomizationCategoryID:
		return fail("Expected this fixture's Hair and Face to share one category")
	if int(categories[category].CameraZoomLevel) != 100:
		return fail("Expected the pinned Face/Hair row to request full zoom")
	Engine.time_scale = 0.1
	var selected: bool = await press("CharCreateNext") and await press("Category_" + category)
	var moving := camera.transform
	Engine.time_scale = 1.0
	if not selected:
		return false
	await settle()
	var close := camera.transform
	if not check_transition(race.name, body, moving, close):
		return false
	if not await press("OptionToggle_%d" % race.hair):
		return false
	if not await press("OptionChoice_%d_%d" % [race.hair, race.style]):
		return false
	await settle()
	if not camera.transform.is_equal_approx(close):
		return fail("A Hair choice must not pull the camera off the selected category")
	if not await save_view(race.name + "-hair"):
		return false
	if not await press("OptionToggle_%d" % race.face):
		return false
	await settle()
	if not camera.transform.is_equal_approx(close):
		return fail("A Face dropdown in the same tab must keep the shot")
	if not await save_view(race.name + "-face"):
		return false
	# Tauren's authored Markings row switches to a wider, lower shot without leaving Customize.
	if race.id == 6:
		if int(categories["5"].CameraZoomLevel) >= int(categories[category].CameraZoomLevel):
			return fail("Expected a lower zoom for Markings")
		if not await press("Category_5"):
			return false
		await settle()
		var markings := camera.transform
		if not check_transition("tauren Face -> Markings", body, markings, close):
			return false
		if not await press("Category_" + category):
			return false
		await settle()
		if not camera.transform.is_equal_approx(close):
			return fail("Returning to the original category must restore its shot")
	return true


func check_transition(name: String, body: Transform3D, middle: Transform3D, close: Transform3D) -> bool:
	var low := aim_height(body)
	var intermediate := aim_height(middle)
	var high := aim_height(close)
	print("%s aim_y=%s eye_z=%s" % [name, [low, intermediate, high], [body.origin.z, middle.origin.z, close.origin.z]])
	return (low < intermediate and intermediate < high
		and body.origin.z > middle.origin.z and middle.origin.z > close.origin.z) or fail(
		"The camera must ease both aim height and zoom for " + name
	)


func aim_height(pose: Transform3D) -> float:
	# Intersect the camera's view axis with the plane through the actor's origin.
	return pose.origin.y - pose.basis.z.y * pose.origin.z / pose.basis.z.z


func read_table(name: String) -> Dictionary:
	var path := ProjectSettings.globalize_path("res://../data/db2/active/" + name + ".csv")
	var file := FileAccess.open(path, FileAccess.READ)
	var result := {}
	if file == null:
		return result
	var columns := file.get_csv_line()
	while not file.eof_reached():
		var fields := file.get_csv_line()
		if fields.size() != columns.size():
			continue
		var row := {}
		for index in range(columns.size()):
			row[columns[index]] = fields[index]
		result[row.ID] = row
	return result


func wait_for_creation() -> bool:
	var deadline := Time.get_ticks_msec() + 60000
	while Time.get_ticks_msec() < deadline:
		await process_frame
		ui = client.get_node_or_null("CharacterCreateUI")
		camera = client.get_node_or_null("CharacterCreateScene/Camera")
		if ui != null and camera != null and client.has_node("CharacterCreateScene/CreationCharacter"):
			return true
	return false


func settle() -> void:
	await create_timer(1.25).timeout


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
