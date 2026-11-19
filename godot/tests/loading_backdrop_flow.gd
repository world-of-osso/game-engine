extends SceneTree

# Render a saved-token login and click Enter World on the private Stormwind fixture.
# Launch with --server 127.0.0.1:<private port>, no --screen, and the disposable
# launcher token/name environment and --render-thread safe for same-frame readback.
# Supply LOAD_PROOF_OUTPUT, LOAD_PROOF_WIDTH and LOAD_PROOF_CHARACTER.
const TIMEOUT := 160000
var client: Node
var output := OS.get_environment("LOAD_PROOF_OUTPUT")
var proof_width := OS.get_environment("LOAD_PROOF_WIDTH").to_int()
var started: int
var captured: Dictionary = {}
var clicked := false
var finished := false

func _initialize() -> void:
	call_deferred("start")

func start() -> void:
	if output.is_empty() or proof_width not in [1920, 2560]:
		fail("Expected output and exact proof width")
		return
	DirAccess.make_dir_recursive_absolute(output)
	root.size = Vector2i(proof_width, 1080)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	started = Time.get_ticks_msec()
	RenderingServer.frame_post_draw.connect(inspect)

func visible_frame(layer_name: String, name: String) -> Control:
	var layer := client.get_node_or_null(layer_name) as CanvasLayer
	if layer == null or not layer.visible:
		return null
	var node := layer.find_child(name, true, false) as Control
	return node if node != null and node.is_visible_in_tree() else null

func inspect() -> void:
	if finished:
		return
	var state: Dictionary = client.account_state()
	var elapsed := Time.get_ticks_msec() - started
	if elapsed > TIMEOUT:
		fail("Timeout: screen=%s status=%s stages=%s" % [state.screen, state.status, captured.keys()])
		return
	if visible_frame("LoginUI", "UsernameInput") != null:
		fail("Login form visible after saved-token launch")
		return
	var status := visible_frame("CharacterSelectStartupUI", "CharSelectGlueDialogText") as Label
	if status != null and status.text in ["Connecting", "Retrieving character list"]:
		var key := "connecting" if status.text == "Connecting" else "retrieving"
		var art := visible_frame("CharacterSelectStartupUI", "LoginBackground")
		observe_art(key, art, state, visible_frame("CharacterSelectStartupUI", "CharSelectGlueDialog"))
	var enter := visible_frame("CharacterSelectUI", "EnterWorld") as Button
	if enter != null and not enter.disabled and not clicked:
		var hero := visible_frame("CharacterSelectUI", "CharSelectCharacterName") as Label
		if hero == null or hero.text != OS.get_environment("LOAD_PROOF_CHARACTER"):
			fail("A different character is selected")
			return
		if not captured.has("connecting") or not captured.has("retrieving"):
			fail("Roster revealed before both glue frames")
			return
		clicked = true
		click.call_deferred(enter.get_global_rect().get_center())
	if state.world_map_id == 0:
		var art := visible_frame("LoadingUI", "LoadingArtwork")
		observe_art("world-loading", art, state, visible_frame("LoadingUI", "LoadingBarBackground"))
	if state.screen == "InWorld":
		if state.world_map_id == 0 and captured.has("world-loading"):
			pass_run("saved-token-to-world")
		else:
			fail("Entered before destination artwork drew")

func observe_art(key: String, art: Control, state: Dictionary, detail: Control) -> void:
	if art == null or captured.has(key):
		return
	var part := art.get_node_or_null("Parts/Part0") as TextureRect
	if part == null or part.texture == null:
		return
	if state.ui_skin != "Forever" or detail == null:
		fail("Expected Forever and visible controls for " + key)
		return
	var image := root.get_texture().get_image()
	if image == null or image.get_size() != Vector2i(proof_width, 1080):
		fail("Unexpected raster size for " + key)
		return
	# Do not accept an unpainted viewport as a capture of the backdrop.
	var center_x := proof_width >> 1
	var upper := image.get_pixel(center_x, 300)
	if upper == image.get_pixel(center_x, 380) and upper == image.get_pixel(center_x + 100, 300):
		return
	var size: Vector2 = part.texture.get_size()
	var rect := part.get_global_rect()
	if not validate_fit(key, size, rect):
		return
	var anchor := detail.get_global_rect()
	print("LOAD_ART %s texture=%s rect=%s detail=%s skin=%s map=%d" % [key, size, rect, anchor, state.ui_skin, state.world_map_id])
	var prefix := output.path_join(key)
	if image.save_png(prefix + ".png") != OK:
		fail("Could not save " + key)
		return
	var crop_rect := Rect2i(int(proof_width / 2) - 225, 250, 450, 200)
	var crop := image.get_region(crop_rect)
	crop.resize(1350, 600, Image.INTERPOLATE_NEAREST)
	if crop.save_png(prefix + "-art-3x.png") != OK:
		fail("Could not save detail crop for " + key)
		return
	captured[key] = true

func validate_fit(key: String, pixels: Vector2, drawn: Rect2) -> bool:
	var world := key == "world-loading"
	var expected_pixels := Vector2(2048, 1024) if world else Vector2(1536, 1024)
	if pixels != expected_pixels:
		fail("%s has source %s; expected %s" % [key, pixels, expected_pixels])
		return false
	var viewport := Vector2(proof_width, 1080)
	var factors := viewport / pixels
	var scale := minf(factors.x, factors.y) if world else maxf(factors.x, factors.y)
	if not drawn.size.is_equal_approx(pixels * scale) or not drawn.get_center().is_equal_approx(viewport / 2.0):
		fail("%s was not drawn centered at uniform scale: %s" % [key, drawn])
		return false
	return true

func click(point: Vector2) -> void:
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
		root.push_input(event, true)
		await process_frame

func pass_run(phase: String) -> void:
	finished = true
	print("PASS LOADING BACKDROP FLOW ", phase, " viewport=", root.size)
	quit(0)

func fail(message: String) -> void:
	finished = true
	push_error("LOADING BACKDROP FLOW: " + message)
	quit(1)
