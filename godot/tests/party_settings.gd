extends SceneTree

# Offline real-engine settings and portrait proof; no server or GameClient login.
const COMPACT_CHECKBOX := "ToggleSwitchparty_compact"

var fixture: Node
var out := OS.get_environment("GODOT_PARTY4_OUTPUT")
var skin := OS.get_environment("GODOT_CAPTURE_SCREEN")

func _initialize() -> void:
	call_deferred("run_test")

func run_test() -> void:
	root.size = Vector2i(1280, 720)
	fixture = ClassDB.instantiate("PartyPortraitFixture")
	root.add_child(fixture)
	check_error(fixture.initialize(skin.begins_with("forever")))
	var names: Array[String] = ["Theron", "Jaina", "Valeera", "Uther"]
	check_error(fixture.set_members(names, true, true))
	await settle()
	var compact: Rect2 = fixture.member_rect("CompactPartyFrameMember1")
	check(compact.size.x > 0 and compact.size.y > 0, "compact default drawn")
	check(fixture.ready_heads() == 0, "compact creates no portrait renders")
	print("PASS party4_engine_compact_default")
	await exercise_settings_panel()
	await capture("portrait")
	var before: Rect2 = fixture.member_rect("PartyMemberFrame1")
	check_error(fixture.settings_action("options_slider:party_width", 120))
	check_error(fixture.settings_action("options_slider:party_height", 60))
	check_error(fixture.settings_action("options_toggle:party_horizontal", 0))
	check_error(fixture.settings_action("options_toggle:party_background", 0))
	await settle()
	await RenderingServer.frame_post_draw
	var without_border := root.get_texture().get_image()
	check_error(fixture.settings_action("options_toggle:party_border", 0))
	await wait_heads(4)
	await RenderingServer.frame_post_draw
	check_border_pixels(without_border, root.get_texture().get_image(), fixture.member_rect("PartyFrame"))
	var after: Rect2 = fixture.member_rect("PartyMemberFrame1")
	var second: Rect2 = fixture.member_rect("PartyMemberFrame2")
	check(after.size.x > before.size.x and after.size.y > before.size.y, "size applies to rendered portrait member")
	check(second.position.x > after.position.x and is_equal_approx(second.position.y, after.position.y), "horizontal portrait layout")
	var head: Dictionary = fixture.portrait_state("Theron")
	var host := fixture.find_child("PartyMemberFrame1Portrait", true, false) as Control
	check((head.rect as Rect2).is_equal_approx(host.get_global_rect()), "head occupies resized host")
	await capture("portrait-horizontal")
	print("PASS party4_engine_live_geometry_and_chrome")
	check_error(fixture.settings_action("options_toggle:party_compact", 0))
	await settle()
	check(fixture.ready_heads() == 0, "compact releases heads")
	check_error(fixture.settings_action("options_reset_layout_settings", 0))
	await settle()
	var reset: Rect2 = fixture.member_rect("CompactPartyFrameMember1")
	check(reset.size.is_equal_approx(compact.size), "Reset restores default compact dimensions")
	print("PASS party4_engine_reset_and_portrait_cleanup")
	fixture.free()
	await settle()
	check(root.find_children("*", "SubViewport", true, false).is_empty(), "fixture cleanup leaves no portrait viewports")
	quit(0)

func exercise_settings_panel() -> void:
	check_error(fixture.show_settings(true))
	await settle()
	var panel := fixture.find_child("OptionsRoot", true, false)
	check(panel != null, "Options panel mounted")
	var ui := panel.find_parent("RegistryCanvas").get_parent()
	var preset := ui.find_child("Choiceui_layoutText", true, false) as Label
	var expected_preset := "Forever" if skin.begins_with("forever") else "Modern"
	check(preset != null and preset.text == expected_preset, "settings selector matches rendered skin")
	for name in [
		COMPACT_CHECKBOX, "ToggleSwitchparty_background", "ToggleSwitchparty_horizontal",
		"ToggleSwitchparty_border", "ToggleSwitchparty_pets", "Sliderparty_width",
		"Sliderparty_height", "Sliderparty_size", "Sliderparty_opacity", "Sliderparty_debuff",
		"Sliderparty_buff", "Sliderparty_defensive", "Choiceparty_sort", "Choiceparty_aura",
	]:
		check((fixture.settings_rect(name) as Rect2).has_area(), "mounted settings control: " + name)

	await scroll_to(COMPACT_CHECKBOX)
	var compact_action := await click_setting(ui, COMPACT_CHECKBOX)
	check(compact_action == "options_toggle:party_compact", "native compact checkbox action")
	check_error(fixture.settings_action(compact_action, 0))
	await wait_heads(4)
	await capture("settings-top")
	await scroll_to("Sliderparty_defensive")
	await capture("settings-bottom")
	print("PASS party4_engine_settings_panel_controls")

	await scroll_to("Choiceparty_sort")
	await click_setting(ui, "Choiceparty_sort")
	check(ui.find_child("OptionsChoicePopupparty_sort", true, false) != null, "sort dropdown expands")
	var sort_action := await click_setting(ui, "Choiceparty_sort2Hit")
	check(sort_action == "options_toggle:party_sort:2", "native alphabetical sort choice action")
	check(ui.find_child("OptionsChoicePopupparty_sort", true, false) == null, "sort dropdown closes")
	check_error(fixture.settings_action(sort_action, 0))
	await wait_heads(4)
	check((fixture.portrait_state("Jaina") as Dictionary).frame == "PartyMemberFrame1Portrait", "alphabetical sort moves head with name")
	check_error(fixture.settings_action("options_toggle:party_sort:1", 0))
	await wait_heads(4)
	print("PASS party4_engine_sort_rebinds_heads")
	check_error(fixture.show_settings(false))

func click_setting(ui: Node, name: String) -> String:
	var control := ui.find_child(name, true, false) as Control
	check(control != null, "native click target: " + name)
	var point := control.get_global_rect().get_center()
	for pressed in [true, false]:
		var event := InputEventMouseButton.new()
		event.position = point
		event.global_position = point
		event.button_index = MOUSE_BUTTON_LEFT
		event.pressed = pressed
		root.push_input(event, true)
		await process_frame
	return ui.call("pop_action")

func check_border_pixels(before: Image, after: Image, rect: Rect2) -> void:
	var changed := 0
	for y in range(maxi(0, floori(rect.position.y) - 1), mini(after.get_height(), ceili(rect.position.y) + 2)):
		for x in range(maxi(0, ceili(rect.position.x) + 1), mini(after.get_width(), floori(rect.end.x) - 1)):
			var a := before.get_pixel(x, y)
			var b := after.get_pixel(x, y)
			if absf(a.r - b.r) + absf(a.g - b.g) + absf(a.b - b.b) > 0.05:
				changed += 1
	if changed <= rect.size.x / 3:
		check(false, "Display Border paints actual edge pixels")
		return
	print("PASS party4_engine_border_paints_pixels")

func scroll_to(name: String) -> void:
	var content: Rect2 = fixture.settings_rect("OptionsContentScroll")
	for attempt in range(80):
		var target: Rect2 = fixture.settings_rect(name)
		check(target.has_area(), "mounted scroll target: " + name)
		if content.encloses(target):
			return
		var wheel := InputEventMouseButton.new()
		wheel.position = content.get_center()
		wheel.global_position = wheel.position
		wheel.button_index = MOUSE_BUTTON_WHEEL_DOWN if target.end.y > content.end.y else MOUSE_BUTTON_WHEEL_UP
		wheel.pressed = true
		root.push_input(wheel, true)
		# Release pointer capture before the next click inside the scroll box.
		wheel.pressed = false
		root.push_input(wheel, true)
		await settle()
	check(false, "settings scroll reaches " + name)

func capture(suffix: String) -> void:
	await settle()
	await RenderingServer.frame_post_draw
	check(root.get_texture().get_image().save_png(out.path_join(skin + "-" + suffix + ".png")) == OK, "save " + suffix)

func wait_heads(count: int) -> void:
	for attempt in range(1200):
		check_error(fixture.tick())
		await process_frame
		if fixture.ready_heads() == count:
			await settle()
			return
	check(false, "portrait loading timeout")

func settle() -> void:
	for index in range(4):
		await process_frame

func check_error(error: String) -> void:
	check(error.is_empty(), error)

func check(ok: bool, message: String) -> void:
	if not ok:
		push_error("FAIL party4: " + message)
		quit(1)
		assert(ok, message)
