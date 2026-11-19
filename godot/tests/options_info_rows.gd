extends "res://tests/startup_game_menu.gd"

# Run with -- --screen gamemenu and an isolated XDG_CONFIG_HOME. The fixture uses
# the real GameClient menu and tooltip canvases without connecting to a server.
const PACING := "VSync switches swap pacing; the frame cap adds a CPU-side limit when enabled"
const ADDON_API := "`addon.createFrame`, `createFontString`, `setPos`, `setPosType`, `setAnchor`, `setSize`, `setText`, `show`, `hide`, and color helpers are live"

func run_test() -> void:
	root.content_scale_size = Vector2i.ZERO
	root.size = Vector2i(1920, 1080)
	var forever := OS.get_environment("GODOT_OPTIONS_INFO_SKIN") != "modern"
	# Standalone Game Menu has no character layout. Select its skin via the existing preview hook.
	var preview := ClassDB.instantiate("RegistryUi") as CanvasLayer
	root.add_child(preview)
	var error: String = preview.call("show_buttonfit_settings_preview", "", false, forever)
	preview.free()
	if not error.is_empty():
		fail(error)
		return
	var client: Node = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	if not await wait_for_startup_menu(client):
		return
	error = inspect_offline_state(client)
	if not error.is_empty():
		fail(error)
		return
	var menu := client.get_node("GameMenuUI")
	if not await click_menu_control(menu, "MenuBtnOptions") or not await click_menu_control(menu, "OptionsTabgraphics"):
		return
	if not await expect_hover(client, menu, "RowLabelframe_pacing_detail", "Presentation", PACING):
		return
	var output := OS.get_environment("GODOT_OPTIONS_INFO_SHOTS")
	if forever and not output.is_empty():
		if not await capture_graphics(client, menu, output):
			return
	if not await click_menu_control(menu, "OptionsTabcontrols"):
		return
	if not await expect_hover(client, menu, "GhostButtoncontrols_bindings", "Binding Groups", "Full binding editor lives in Keybindings"):
		return
	if not await click_menu_control(menu, "OptionsTabinterface"):
		return
	if not await expect_hover(client, menu, "ActionButtonreset_window_positions", "Reset Window Positions", "Moved windows reopen in their default slots"):
		return
	if not await click_menu_control(menu, "OptionsAddOnsTabControl"):
		return
	if not await expect_hover(client, menu, "RowLabelsocial_api", "Addon API", ADDON_API):
		return
	await move_pointer(Vector2(20, 20))
	if client.tooltip_state().visible:
		fail("Leaving the Settings row must hide the tooltip")
		return
	print("PASS Options descriptions: ", "Forever" if forever else "Modern", " info, disabled and enabled button hover, Addon API wrap, no inline text, hide on leave")
	quit(0)

func click_menu_control(menu: Node, name: String) -> bool:
	var control := menu.find_child(name, true, false) as Control
	if control == null or not control.is_visible_in_tree():
		fail("Missing Options control: " + name)
		return false
	await click(control)
	return true

func expect_hover(client: Node, menu: Node, target_name: String, title: String, description: String) -> bool:
	var target := menu.find_child(target_name, true, false) as Control
	if target == null or not target.is_visible_in_tree():
		fail("Missing Options hover target: " + target_name)
		return false
	for label: Label in menu.find_children("*", "Label", true, false):
		if label.text == description:
			fail("Options mounted an inline copy of the description: " + label.name)
			return false
	await move_pointer(target.get_global_rect().get_center())
	var state: Dictionary = client.tooltip_state()
	var lines := PackedStringArray()
	for line: String in state.lines:
		lines.append(line.trim_suffix("|"))
	if not state.visible or state.title != title or " ".join(lines) != description:
		fail("Expected the unchanged hover tooltip for %s, got %s" % [target_name, state])
		return false
	if description == ADDON_API and lines.size() < 2:
		fail("The long Addon API tooltip must wrap")
		return false
	return true

func move_pointer(point: Vector2) -> void:
	var motion := InputEventMouseMotion.new()
	motion.position = point
	motion.global_position = point
	root.push_input(motion, true)
	await process_frame
	await process_frame

func capture_graphics(client: Node, menu: Node, directory: String) -> bool:
	var title := menu.find_child("GraphicsDisplaySection", true, false) as Control
	var label := menu.find_child("RowLabelframe_pacing_detail", true, false) as Control
	var tooltip := client.get_node("GameTooltipUI").find_child("TooltipFrame", true, false) as Control
	if tooltip == null or not tooltip.is_visible_in_tree():
		fail("Graphics tooltip did not mount on the native canvas")
		return false
	await RenderingServer.frame_post_draw
	var rect := title.get_global_rect().merge(label.get_global_rect()).merge(tooltip.get_global_rect())
	var image := root.get_texture().get_image()
	var bounds := Rect2i(rect.grow(8)).intersection(Rect2i(Vector2i.ZERO, image.get_size()))
	var crop := image.get_region(bounds)
	crop.resize(3 * crop.get_width(), 3 * crop.get_height(), Image.INTERPOLATE_NEAREST)
	var path := directory.path_join("forever-graphics-frame-pacing-tooltip-3x.png")
	if crop.save_png(path) != OK:
		fail("Cannot save Graphics tooltip crop: " + path)
		return false
	print("CAPTURE ", path, " source=", bounds, " hover=", label.get_global_rect().get_center())
	return true
