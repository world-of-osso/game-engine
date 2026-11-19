extends SceneTree

## Normal --screen inworld startup against the owned Goldshire fixture on UDP 5981.
## LOC_CAPTURE_DIR receives the untouched frame and its 3× chat crop.

const WAIT_MS := 240000
const CHARACTER := "Fbloc"
var client: Node

func _initialize() -> void:
	Engine.max_fps = 30
	call_deferred("run_test")

func run_test() -> void:
	var args := OS.get_cmdline_user_args()
	var server := args.find("--server")
	var output := OS.get_environment("LOC_CAPTURE_DIR")
	if server < 0 or server + 1 >= args.size() or args[server + 1] != "127.0.0.1:5981" or output.is_empty():
		fail("Expected private UDP 5981 and LOC_CAPTURE_DIR")
		return
	root.size = Vector2i(1280, 720)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	if not await wait_for_goldshire():
		return
	var chat := client.get_node("ChatFrameUI")
	var player := client.get_node("WorldUnits/" + CHARACTER) as Node3D
	if not await submit_loc(chat, player):
		return
	var bounds := await check_chat_output(chat)
	if not bounds.has_area() or not await capture(output, bounds):
		return
	print("ALL_CASES_DONE 1/1")
	client.free()
	quit(0)

func wait_for_goldshire() -> bool:
	var deadline := Time.get_ticks_msec() + WAIT_MS
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var state: Dictionary = client.account_state()
		if state.screen != "InWorld" or state.terrain.pending_count != 0 or state.local_server_position == null:
			continue
		if state.ui_skin != "Forever" or state.world_map_id != 0 or state.area_id != 87:
			return fail("Expected Forever, Eastern Kingdoms and Goldshire; got %s/%s/%s" % [state.ui_skin, state.world_map_id, state.area_id])
		if client.has_node("ChatFrameUI") and client.has_node("WorldUnits/" + CHARACTER):
			return true
	return fail("Timed out waiting for private Goldshire world: " + str(client.account_state().status))

func submit_loc(chat: Node, player: Node3D) -> bool:
	key(KEY_ENTER, true)
	key(KEY_ENTER, false)
	await process_frame
	var input := chat.find_child("ChatFrame1EditBox", true, false) as LineEdit
	if input == null or not input.has_focus():
		return fail("Enter did not focus the chat edit box")
	for code in [KEY_SLASH, KEY_L, KEY_O, KEY_C]:
		var character := "/" if code == KEY_SLASH else OS.get_keycode_string(code).to_lower()
		key(code, true, character.unicode_at(0))
		await process_frame
		key(code, false)
	if input.text != "/loc" or chat.frame_text("ChatFrame1EditBox") != "/loc":
		return fail("Typed /loc did not reach the chat model: " + input.text)
	var rendered := player.position
	var authority: Vector3 = client.account_state().local_server_position
	# Change only the view node for the synchronous input dispatch, not the replica or server.
	player.position.x += 50.0
	print("LOC_SUBMIT rendered=", player.position, " authoritative=", authority)
	key(KEY_ENTER, true)
	key(KEY_ENTER, false)
	player.position = rendered
	return true

func check_chat_output(chat: Node) -> Rect2:
	var deadline := Time.get_ticks_msec() + 10000
	var authority: Vector3 = client.account_state().local_server_position
	# Elwynn UiMap 37: UiMapAssignment 39462. Derive expected UVs separately from the host.
	var x_percent := 100.0 * (1535.42004 + authority.z) / 3470.84008
	var y_percent := 100.0 * (-7939.58008 - authority.x) / 2314.62012
	var expected := "Eastern Kingdoms / Elwynn Forest (Goldshire): %.2f, %.2f, %.2f | %.2f%%, %.2f%%" % [authority.x, -authority.z, authority.y, x_percent, y_percent]
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var bounds := assert_system_line(chat, expected)
		if bounds.has_area():
			print("LOC_CHAT ", expected)
			print("LOC_AUTHORITY ", authority)
			return bounds
	var actual := []
	for label: Label in chat.find_children("ChatFrame1MessagesRow*Run*", "Label", true, false):
		if label.is_visible_in_tree():
			actual.append([label.text, label.get_theme_color("font_color")])
	fail("Expected '%s'; visible chat: %s" % [expected, actual])
	return Rect2()

func assert_system_line(chat: Node, expected: String) -> Rect2:
	var labels: Array = chat.find_children("ChatFrame1MessagesRow*Run*", "Label", true, false)
	labels = labels.filter(func(label): return label.is_visible_in_tree())
	labels.sort_custom(func(a, b): return a.get_global_rect().position.y < b.get_global_rect().position.y)
	var text := ""
	var bounds := Rect2()
	for label: Label in labels:
		if label.text.begins_with("Eastern Kingdoms / "):
			text = ""
			bounds = Rect2()
		if not bounds.has_area() and not label.text.begins_with("Eastern Kingdoms / "):
			continue
		if not label.get_theme_color("font_color").is_equal_approx(Color.YELLOW):
			return Rect2()
		text += (" " if not text.is_empty() else "") + label.text.strip_edges()
		var rect := label.get_global_rect()
		bounds = bounds.merge(rect) if bounds.has_area() else rect
		if text == expected:
			return bounds
	return Rect2()

func capture(output: String, bounds: Rect2) -> bool:
	await RenderingServer.frame_post_draw
	var image := root.get_texture().get_image()
	if image.save_png(output.path_join("forever-loc.png")) != OK:
		return fail("Could not save the original frame")
	var rect := Rect2i(bounds.grow(6.0)).intersection(Rect2i(Vector2i.ZERO, image.get_size()))
	var crop := image.get_region(rect)
	crop.resize(rect.size.x * 3, rect.size.y * 3, Image.INTERPOLATE_NEAREST)
	if crop.save_png(output.path_join("forever-loc-3x.png")) != OK:
		return fail("Could not save the 3× crop")
	print("LOC_CROP ", rect)
	return true

func key(code: Key, pressed: bool, unicode: int = 0) -> void:
	var event := InputEventKey.new()
	event.keycode = code
	event.physical_keycode = code
	event.unicode = unicode
	event.pressed = pressed
	root.push_input(event, true)

func fail(message: String) -> bool:
	printerr("FAIL ", message)
	quit(1)
	return false
