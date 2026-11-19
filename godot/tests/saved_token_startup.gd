extends SceneTree

# Launch with --server 127.0.0.1:<private port> and no --screen. The harness requires
# TOKEN_STARTUP_CASE=roster|rejected|logout, TOKEN_STARTUP_SERVER, TOKEN_STARTUP_OUTPUT,
# and (for roster/logout) TOKEN_STARTUP_CHARACTER. Optional TOKEN_STARTUP_SAVE_FRAMES=1
# saves one lossless PNG per frame, not one sample per timer tick.
const EXPIRED := "Saved session expired. Please log in again."
const CONNECTING := "Connecting"
const RETRIEVING := "Retrieving character list"
const FRAME_TIMEOUT_MS := 120000

var client: Node
var mode: String
var outfile: String
var endpoint_token: String
var character: String
var save_frames: bool
var trace: FileAccess
var frame := 0
var started: int
var connecting_seen := false
var retrieving_seen := false
var roster_seen := false
var login_seen := false
var back_clicked := false
var finished := false

func _initialize() -> void:
	mode = OS.get_environment("TOKEN_STARTUP_CASE")
	outfile = OS.get_environment("TOKEN_STARTUP_OUTPUT")
	character = OS.get_environment("TOKEN_STARTUP_CHARACTER")
	save_frames = OS.get_environment("TOKEN_STARTUP_SAVE_FRAMES") == "1"
	var server := OS.get_environment("TOKEN_STARTUP_SERVER")
	if mode not in ["roster", "rejected", "logout"] or outfile.is_empty() or not server.begins_with("127.0.0.1:"):
		fail("expected a proof case, output folder and private loopback server")
		return
	if mode != "rejected" and character.is_empty():
		fail("expected authoritative roster character name")
		return
	endpoint_token = ProjectSettings.globalize_path("res://../data/auth_token." + server.replace(":", "_"))
	if not FileAccess.file_exists(endpoint_token):
		fail("expected a saved token at launch")
		return
	DirAccess.make_dir_recursive_absolute(outfile)
	trace = FileAccess.open(outfile.path_join("frames.tsv"), FileAccess.WRITE)
	if trace == null:
		fail("could not open frame ledger")
		return
	trace.store_line("frame\tms\tlogin_visible\tstatus\tglue_art_visible\troster_visible\tskin\tdialog_rect")
	root.size = Vector2i(1280, 720)
	client = load("res://scenes/client.tscn").instantiate()
	started = Time.get_ticks_msec()
	RenderingServer.frame_post_draw.connect(record_frame)
	root.add_child(client)
	current_scene = client

func visible_control(layer_name: String, name: String) -> Control:
	var layer := client.get_node_or_null(layer_name) as CanvasLayer
	if layer == null or not layer.visible:
		return null
	var control := layer.find_child(name, true, false) as Control
	if control != null and control.is_visible_in_tree():
		return control
	return null

func record_frame() -> void:
	if finished:
		return
	frame += 1
	var elapsed := Time.get_ticks_msec() - started
	var state: Dictionary = client.account_state()
	var status := visible_control("CharacterSelectStartupUI", "CharSelectGlueDialogText") as Label
	var label := status.text if status != null else ""
	var dialog := visible_control("CharacterSelectStartupUI", "CharSelectGlueDialog")
	var bounds := str(dialog.get_global_rect()) if dialog != null else ""
	var login := visible_control("LoginUI", "LoginRoot") != null or visible_control("LoginUI", "UsernameInput") != null
	var backdrop := visible_control("CharacterSelectStartupUI", "LoginBackground") != null
	var card := visible_control("CharacterSelectUI", "CharCard_0")
	trace.store_line("%d\t%d\t%d\t%s\t%d\t%d\t%s\t%s" % [frame, elapsed, int(login), label, int(backdrop), int(card != null), state.ui_skin, bounds])
	if (status != null or card != null) and state.ui_skin != "Forever":
		fail("saved-token glue did not use Forever")
		return
	if save_frames and not save_frame("frame-%04d.png" % frame):
		return
	if elapsed > FRAME_TIMEOUT_MS:
		fail("no terminal screen; last status: " + label)
		return
	if login:
		verify_login()
		return
	if label in [CONNECTING, RETRIEVING] and not backdrop:
		fail("Saved-token glue is missing the shared login backdrop")
		return
	if label == CONNECTING:
		connecting_seen = true
	if label == RETRIEVING:
		if not connecting_seen:
			fail("retrieval preceded the Connecting frame")
			return
		retrieving_seen = true
	if card == null:
		return
	if status != null:
		fail("roster revealed beneath the startup dialog")
		return
	if not roster_seen:
		verify_roster()
		return
	if mode == "roster" and save_frame("roster.png"):
		finish("roster")

func verify_login() -> void:
	var state: Dictionary = client.account_state()
	var status := visible_control("LoginUI", "LoginStatus") as Label
	if mode == "rejected" and connecting_seen and not retrieving_seen and state.reply_received and status != null and status.text == EXPIRED:
		finish_login("rejected")
		return
	if mode == "logout" and roster_seen and back_clicked and state.screen == "Login" and not state.connected:
		finish_login("logout")
		return
	fail("login form was visible before token rejection or Back")

func verify_roster() -> void:
	if mode == "rejected" or not connecting_seen or not retrieving_seen:
		fail("unexpected roster or missing startup dialog states")
		return
	var state: Dictionary = client.account_state()
	var name_label := visible_control("CharacterSelectUI", "CharSelectCharacterName") as Label
	var enter := visible_control("CharacterSelectUI", "EnterWorld") as Button
	if not state.reply_received or enter == null or enter.disabled or name_label == null or name_label.text != character:
		fail("revealed roster is not usable or does not show the server character")
		return
	roster_seen = true
	if mode == "roster":
		# The separate rendering thread can present the previous UI state on the
		# first draw callback following a scene-tree transition.
		return
	var back := visible_control("CharacterSelectUI", "BackToLogin") as Control
	if back == null:
		fail("no Back button on the roster")
		return
	click_back.call_deferred(back.get_global_rect().get_center())

func click_back(point: Vector2) -> void:
	var motion := InputEventMouseMotion.new()
	motion.position = point
	root.push_input(motion, true)
	await process_frame
	for pressed in [true, false]:
		var event := InputEventMouseButton.new()
		event.button_index = MOUSE_BUTTON_LEFT
		event.position = point
		event.global_position = point
		event.pressed = pressed
		if not pressed:
			back_clicked = true
		root.push_input(event, true)
		await process_frame

func finish_login(result: String) -> void:
	if visible_control("CharacterSelectStartupUI", "CharSelectGlueDialog") != null:
		fail("startup dialog remains visible on Login")
		return
	if FileAccess.file_exists(endpoint_token):
		fail("token persisted after rejection or account logout")
		return
	if not login_seen:
		login_seen = true
		return
	if save_frame("login.png"):
		finish(result)

func save_frame(name: String) -> bool:
	var image := root.get_texture().get_image()
	if image == null or image.is_empty() or image.save_png(outfile.path_join(name)) != OK:
		fail("could not record rendered frame " + name)
		return false
	return true

func finish(result: String) -> void:
	finished = true
	trace.flush()
	print("PASS SAVED_TOKEN_STARTUP case=%s rendered_frames=%d" % [result, frame])
	quit(0)

func fail(message: String) -> void:
	finished = true
	if trace != null:
		trace.flush()
	push_error("SAVED_TOKEN_STARTUP: " + message)
	quit(1)
