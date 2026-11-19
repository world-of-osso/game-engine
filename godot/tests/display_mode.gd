extends "res://tests/display_options.gd"

# Run twice in the same owned OS profile, with --resolution 1280x800 and -- --screen gamemenu.
# DISPLAY_MODE_PASS=select|reload. First run starts without an options_settings.ron.
# DISPLAY_MODE_CAPTURE_DIR optionally records Forever frames and crop bounds.
# DISPLAY_MODE_SAMPLE_DIR optionally rendezvous with an OS window inspector.
const CHOICE := "Choicedisplay_mode"
const FULLSCREEN_LABEL := "Fullscreen (Windowed)"
const WINDOWED_LABEL := "Windowed"

func run_test() -> void:
	var pass_name := OS.get_environment("DISPLAY_MODE_PASS")
	if pass_name not in ["select", "reload"] or DisplayServer.get_name() == "headless":
		fail("Display Mode fixture requires select|reload and a native display server")
		return
	var options := fixture_options_path()
	if options.is_empty():
		fail("Set DISPLAY_MODE_CONFIG_HOME to this process's owned OS config home")
		return
	var reload := pass_name == "reload"
	if reload and saved_option_value(options, "displayMode") != "Some(WindowedFullscreen)":
		fail("Fresh process did not receive the saved fullscreen preference")
		return
	if not reload and FileAccess.file_exists(options):
		fail("Select pass requires a fresh config with no options file")
		return
	var starting_mode := DisplayServer.WINDOW_MODE_WINDOWED
	if reload:
		starting_mode = DisplayServer.WINDOW_MODE_FULLSCREEN
	elif OS.get_environment("DISPLAY_MODE_START_MAXIMIZED") == "1":
		starting_mode = DisplayServer.WINDOW_MODE_MAXIMIZED
	# Observe the engine's first window before the production GameClient scene is constructed.
	if not await observe_mode(starting_mode, pass_name + "-startup"):
		return
	var client: Node = load("res://scenes/client.tscn").instantiate()
	if not seed_forever_art():
		return
	root.add_child(client)
	if not await wait_for_startup_menu(client) or inspect_standalone_menu(client) != "":
		fail("The production Game Menu did not open offline")
		return
	if not await click_named(client, "MenuBtnOptions") or not await click_named(client, "OptionsTabgraphics"):
		return
	if not expect_selected(client, FULLSCREEN_LABEL if reload else WINDOWED_LABEL):
		return
	if reload:
		if not await click_named(client, "OptionsDefaultsButton"):
			return
		if not await observe_mode(DisplayServer.WINDOW_MODE_WINDOWED, "reload-defaults"):
			return
		if not expect_selected(client, WINDOWED_LABEL) or not expect_saved(options, "Windowed"):
			return
	else:
		if not await choose(client, options, true, "select-fullscreen"):
			return
		if not await capture(client):
			return
		if not await choose(client, options, false, "select-windowed"):
			return
		if not await choose(client, options, true, "select-fullscreen-for-reload"):
			return
	print("PASS Display Mode ", pass_name, ": production Options controls, native mode, and saved preference")
	quit(0)

func fixture_options_path() -> String:
	var config := OS.get_environment("DISPLAY_MODE_CONFIG_HOME")
	var live := OS.get_environment("APPDATA" if OS.has_feature("windows") else "XDG_CONFIG_HOME")
	if not config.is_absolute_path() or config.simplify_path() != live.simplify_path():
		return ""
	return config.path_join("world-of-osso/options_settings.ron")

func seed_forever_art() -> bool:
	# The offline GameMenu does not select a character layout. Set the skin with the existing
	# Forever preview hook, then discard the preview before opening the real menu.
	var probe: Node = ClassDB.instantiate("RegistryUi")
	root.add_child(probe)
	var error: String = probe.call("show_buttonfit_settings_preview", "", false, true)
	probe.free()
	if not error.is_empty():
		fail("Cannot set Forever art: " + error)
	return error.is_empty()

func choose(client: Node, options: String, fullscreen: bool, stage: String) -> bool:
	if not await click_named(client, CHOICE):
		return false
	var popup := option_control(client, "OptionsChoicePopupdisplay_mode")
	var first := option_control(client, CHOICE + "1Hit")
	var second := option_control(client, CHOICE + "0Hit")
	if popup == null or first == null or second == null or not popup.is_visible_in_tree():
		fail("Missing Display Mode radio menu")
		return false
	if first.get_global_rect().position.y >= second.get_global_rect().position.y:
		fail("Fullscreen (Windowed) must precede Windowed")
		return false
	if not expect_text(client, CHOICE + "1HitText", FULLSCREEN_LABEL) or not expect_text(client, CHOICE + "0HitText", WINDOWED_LABEL):
		return false
	if not await click_named(client, CHOICE + ("1Hit" if fullscreen else "0Hit")):
		return false
	var mode := DisplayServer.WINDOW_MODE_FULLSCREEN if fullscreen else DisplayServer.WINDOW_MODE_WINDOWED
	if not await observe_mode(mode, stage) or not expect_selected(client, FULLSCREEN_LABEL if fullscreen else WINDOWED_LABEL):
		return false
	return expect_saved(options, "WindowedFullscreen" if fullscreen else "Windowed")

func expect_saved(options: String, value: String) -> bool:
	if saved_option_value(options, "displayMode") == "Some(%s)" % value:
		return true
	fail("Options did not save displayMode: " + value)
	return false

func expect_selected(client: Node, label: String) -> bool:
	var apply := option_control(client, "OptionsApplyButton")
	if apply != null and apply.is_visible_in_tree():
		fail("Display Mode must apply without the Apply button")
		return false
	return expect_text(client, CHOICE + "Text", label)

func expect_text(client: Node, name: String, label: String) -> bool:
	var control := option_control(client, name) as Label
	if control != null and control.is_visible_in_tree() and control.text == label:
		return true
	fail("Expected visible text %s on %s" % [label, name])
	return false

func click_named(client: Node, name: String) -> bool:
	var control := option_control(client, name)
	if control == null or not control.is_visible_in_tree():
		fail("Missing Options control: " + name)
		return false
	await click(control)
	return true

func observe_mode(wanted: DisplayServer.WindowMode, stage: String) -> bool:
	var deadline := Time.get_ticks_msec() + MENU_WAIT_MS
	var hwnd := DisplayServer.window_get_native_handle(DisplayServer.WINDOW_HANDLE)
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var size := DisplayServer.window_get_size()
		var screen := DisplayServer.screen_get_size(DisplayServer.window_get_current_screen())
		if DisplayServer.window_get_mode() != wanted:
			continue
		if wanted == DisplayServer.WINDOW_MODE_FULLSCREEN and size != screen:
			continue
		if wanted == DisplayServer.WINDOW_MODE_WINDOWED and DisplayServer.window_get_flag(DisplayServer.WINDOW_FLAG_BORDERLESS):
			continue
		print("MODE ", stage, " driver=", DisplayServer.get_name(), " mode=", wanted, " size=", size, " monitor=", screen, " native_handle=", hwnd)
		return await sample_native_window(stage, hwnd)
	fail("%s expected mode %s, saw %s, size %s" % [stage, wanted, DisplayServer.window_get_mode(), DisplayServer.window_get_size()])
	return false

func sample_native_window(stage: String, handle: int) -> bool:
	var directory := OS.get_environment("DISPLAY_MODE_SAMPLE_DIR")
	if directory.is_empty():
		return true
	var marker := directory.path_join(stage)
	var file := FileAccess.open(marker + ".pid", FileAccess.WRITE)
	if file == null:
		fail("Cannot write window inspection marker: " + marker)
		return false
	file.store_string("%d %d" % [OS.get_process_id(), handle])
	file.close()
	var deadline := Time.get_ticks_msec() + MENU_WAIT_MS
	while Time.get_ticks_msec() < deadline:
		await process_frame
		if FileAccess.file_exists(marker + ".ok"):
			return true
	fail("No native window inspection acknowledgement: " + stage)
	return false

func capture(client: Node) -> bool:
	var directory := OS.get_environment("DISPLAY_MODE_CAPTURE_DIR")
	if directory.is_empty():
		return true
	var row := option_control(client, "ChoiceRowdisplay_mode")
	if row == null:
		fail("Missing capture row")
		return false
	for state in ["selected", "dropdown"]:
		if state == "dropdown" and not await click_named(client, CHOICE):
			return false
		await RenderingServer.frame_post_draw
		var rect := row.get_global_rect()
		if state == "dropdown":
			var popup := option_control(client, "OptionsChoicePopupdisplay_mode")
			if popup == null:
				fail("Missing capture dropdown")
				return false
			rect = rect.merge(popup.get_global_rect())
		var image := root.get_texture().get_image()
		var crop := Rect2i(rect.grow(4.0)).intersection(Rect2i(Vector2i.ZERO, image.get_size()))
		var rendered := image.get_region(crop)
		rendered.resize(3 * rendered.get_width(), 3 * rendered.get_height(), Image.INTERPOLATE_NEAREST)
		var path := directory.path_join("forever-display-mode-%s-3x.png" % state)
		if rendered.save_png(path) != OK:
			fail("Cannot save " + path)
			return false
		print("CAPTURE ", path, " source=", crop)
	# Restore the closed dropdown before the next selection.
	return await click_named(client, CHOICE)
