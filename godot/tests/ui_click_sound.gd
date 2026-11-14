extends SceneTree

var failures := 0

func require(ok: bool, message: String) -> void:
	if not ok:
		push_error(message)
		failures += 1

func pointer(position: Vector2, button: MouseButton, down: bool) -> void:
	var event := InputEventMouseButton.new()
	event.button_index = button
	event.position = position
	event.pressed = down
	root.push_input(event, true)

func _initialize() -> void:
	call_deferred("run_test")

func check_owned_click(fps: int, label: String) -> void:
	var original_fps := Engine.max_fps
	var client: Node = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var client_ui := client.get_node_or_null("LoginUI")
	var client_sound := client.get_node_or_null("NativeSound")
	var sound_kits := client.get_node_or_null("NativeSound/UiSoundKits")
	var deadline := Time.get_ticks_msec() + 120000
	while (
		(client_ui == null or client_sound == null or sound_kits == null)
		and Time.get_ticks_msec() < deadline
	):
		await process_frame
		client_ui = client.get_node_or_null("LoginUI")
		client_sound = client.get_node_or_null("NativeSound")
		sound_kits = client.get_node_or_null("NativeSound/UiSoundKits")
	if client_ui == null or client_sound == null or sound_kits == null:
		require(false, "%s GameClient did not own login UI and UI SoundKits" % label)
	else:
		var canvas := client_ui.find_child("RegistryCanvas", true, false) as Control
		require(canvas != null and canvas.scale.is_equal_approx(Vector2.ONE * 1.25) and canvas.size.is_equal_approx(Vector2(root.size) / 1.25), "%s first visible login canvas must use saved nonworld scale" % label)
		var login_button := client_ui.find_child("ConnectButton", true, false) as Button
		if login_button == null:
			require(false, "%s GameClient login button missing" % label)
		else:
			var players: Array[AudioStreamPlayer] = []
			var completions := [0]
			sound_kits.child_entered_tree.connect(func(node: Node) -> void:
				var player := node as AudioStreamPlayer
				if player != null:
					players.append(player)
					player.finished.connect(func(): completions[0] += 1)
			)
			var before_state: Dictionary = client.merchant_state()
			var before_kits: Array = before_state.get("ui_sounds", [])
			Engine.max_fps = fps
			pointer(login_button.get_global_rect().get_center(), MOUSE_BUTTON_LEFT, true)
			for frame in range(3):
				await process_frame
				if not players.is_empty():
					var latest_player: AudioStreamPlayer = players.back()
					if latest_player.playing or completions[0] == 1:
						break
			var player: AudioStreamPlayer = players.back() if not players.is_empty() else null
			var loaded_ogg := false
			var gain_matches := false
			if player != null and player.stream != null:
				loaded_ogg = player.stream is AudioStreamOggVorbis and player.stream.resource_name == "567407"
				gain_matches = absf(player.volume_linear - 0.4) < 0.001
			var after_state: Dictionary = client.merchant_state()
			var after_kits: Array = after_state.get("ui_sounds", [])
			var kit_emitted := after_kits.count(856) == before_kits.count(856) + 1
			var playing := player != null and player.playing
			var played: bool = player != null and (playing or completions[0] == 1)
			var observed := "kit=%s ogg=%s gain=%s playing=%s completions=%d before=%s after=%s" % [
				kit_emitted,
				loaded_ogg,
				gain_matches,
				playing,
				completions[0],
				before_kits,
				after_kits,
			]
			require(
				kit_emitted and loaded_ogg and gain_matches and played,
				"%s GameClient click mismatch: %s" % [label, observed],
			)
			pointer(login_button.get_global_rect().get_center(), MOUSE_BUTTON_LEFT, false)
			await process_frame
	Engine.max_fps = original_fps
	client.queue_free()
	await process_frame

func run_test() -> void:
	root.size = Vector2i(1280, 720)
	var original_config := OS.get_environment("XDG_CONFIG_HOME")
	var config_dir := OS.get_cache_dir().path_join("game-engine-ui-click-%d" % OS.get_process_id())
	var options_dir := config_dir.path_join("world-of-osso")
	if DirAccess.make_dir_recursive_absolute(options_dir) != OK:
		require(false, "Cannot create isolated UI click options directory")
		quit(1)
		return
	var options_path := options_dir.path_join("options_settings.ron")
	var options := FileAccess.open(options_path, FileAccess.WRITE)
	if options == null:
		require(false, "Cannot write isolated UI click options")
		remove_isolated_options(original_config, options_path, options_dir, config_dir)
		quit(1)
		return
	options.store_string("(graphics:(uiScale:1.25),sound:(master_volume:1.0,ambient_volume:0.3,effects_volume:0.8,music_volume:0.45,music_enabled:true,muted:false))")
	options.close()
	OS.set_environment("XDG_CONFIG_HOME", config_dir)
	await check_owned_click(0, "default FPS")
	var ui: Node = ClassDB.instantiate("RegistryUi")
	root.add_child(ui)
	require(ui.show_login() == "", "login projection failed")
	var connect := ui.find_child("ConnectButton", true, false) as Button
	var username := ui.find_child("UsernameInput", true, false) as LineEdit
	if connect == null or username == null:
		require(false, "native click fixture nodes missing")
		remove_isolated_options(original_config, options_path, options_dir, config_dir)
		quit(1)
		return
	var pos := connect.get_global_rect().get_center()
	pointer(pos, MOUSE_BUTTON_LEFT, true)
	await process_frame
	ui.sync_input()
	var click_sounds: PackedInt32Array = ui.pop_ui_sound_kits()
	require(click_sounds.size() == 1 and click_sounds[0] == 856, "eligible Forever Glue left down must emit default SoundKit 856")
	pointer(pos, MOUSE_BUTTON_LEFT, false)
	await process_frame
	ui.sync_input()
	require(ui.pop_ui_sound_kits().size() == 0, "release must not click")
	pointer(pos, MOUSE_BUTTON_RIGHT, true)
	await process_frame
	ui.sync_input()
	require(ui.pop_ui_sound_kits().size() == 0, "right down must not click")
	pointer(pos, MOUSE_BUTTON_RIGHT, false)
	await process_frame
	connect.focus_mode = Control.FOCUS_ALL
	connect.grab_focus()
	var enter := InputEventKey.new()
	enter.keycode = KEY_ENTER
	enter.pressed = true
	root.push_input(enter, true)
	await process_frame
	ui.sync_input()
	require(ui.pop_ui_sound_kits().size() == 0, "keyboard submit must not click")
	connect.pressed.emit()
	ui.sync_input()
	require(ui.pop_ui_sound_kits().size() == 0, "programmatic action must not click")
	pointer(username.get_global_rect().get_center(), MOUSE_BUTTON_LEFT, true)
	await process_frame
	ui.sync_input()
	require(ui.pop_ui_sound_kits().size() == 0, "nonactionable edit box must not click")
	pointer(username.get_global_rect().get_center(), MOUSE_BUTTON_LEFT, false)
	await process_frame
	require(ui.set_connecting(true) == "", "disable button failed")
	pointer(pos, MOUSE_BUTTON_LEFT, true)
	await process_frame
	ui.sync_input()
	require(ui.pop_ui_sound_kits().size() == 0, "disabled button must not click")
	pointer(pos, MOUSE_BUTTON_LEFT, false)
	await process_frame
	ui.queue_free()
	await process_frame

	var roster_ui: Node = ClassDB.instantiate("RegistryUi")
	root.add_child(roster_ui)
	require(roster_ui.show_character_select() == "", "character selection projection failed")
	var child := roster_ui.find_child("CharSelectEmptyCardBackdrop", true, false) as Control
	if child != null:
		pointer(child.get_global_rect().get_center(), MOUSE_BUTTON_LEFT, true)
		await process_frame
		roster_ui.sync_input()
		require(roster_ui.pop_ui_sound_kits().size() == 1, "clickable ancestor must emit one SoundKit")
		pointer(child.get_global_rect().get_center(), MOUSE_BUTTON_LEFT, false)
		await process_frame
	else:
		require(false, "clickable ancestor fixture child missing")
	roster_ui.queue_free()
	await process_frame

	await check_owned_click(5, "5 FPS")
	remove_isolated_options(original_config, options_path, options_dir, config_dir)
	if failures == 0:
		print("PASS: native pointer SoundKit routing, Ogg resolution, authored volume and eligibility")
	quit(1 if failures else 0)

func remove_isolated_options(original_config: String, options_path: String, options_dir: String, config_dir: String) -> void:
	if original_config.is_empty():
		OS.unset_environment("XDG_CONFIG_HOME")
	else:
		OS.set_environment("XDG_CONFIG_HOME", original_config)
	if FileAccess.file_exists(options_path):
		DirAccess.remove_absolute(options_path)
	if DirAccess.dir_exists_absolute(options_dir):
		DirAccess.remove_absolute(options_dir)
	if DirAccess.dir_exists_absolute(config_dir):
		DirAccess.remove_absolute(config_dir)
