extends SceneTree

# --screen charcreate-customize; trigger a real validation error without an account.
func _initialize() -> void:
	call_deferred("run")


func run() -> void:
	root.size = Vector2i(1280, 720)
	var client: Node = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var ui: Node
	var deadline := Time.get_ticks_msec() + 60000
	while Time.get_ticks_msec() < deadline:
		await process_frame
		ui = client.get_node_or_null("CharacterCreateUI")
		if ui != null and ui.find_child("CharCreateNameInput", true, false) != null:
			break
	var error: String = client.preview_world_skin(true)
	if error.is_empty():
		error = await verify_status(ui)
	client.queue_free()
	await process_frame
	if not error.is_empty():
		push_error(error)
		quit(1)
		return
	print("ALL_CASES_DONE 1/1")
	quit(0)


func verify_status(ui: Node) -> String:
	if ui == null:
		return "Missing the offline customization UI"
	var create := ui.find_child("CharCreateButton", true, false) as Button
	var input := ui.find_child("CharCreateNameInput", true, false) as LineEdit
	if create == null or input == null or not input.text.is_empty():
		return "Expected an empty name before validation"
	create.pressed.emit()
	await process_frame
	await process_frame
	var error := ui.find_child("CharCreateError", true, false) as Label
	var icon := ui.find_child("CharCreateNameAvailability", true, false) as Control
	if error == null or not error.is_visible_in_tree() or error.text != "Please enter a name":
		return "Validation must display the native error text"
	if error.get_theme_font_size("font_size") != 14 or error.get_theme_color("font_shadow_color") != Color.BLACK:
		return "Retail GameFontNormalMed2 Roman must have 14 px type and a black shadow"
	if error.get_theme_color("font_color") != Color(1.0, 0.1, 0.1, 1.0):
		return "Name validation text must be red"
	if icon == null or not icon.is_visible_in_tree():
		return "Missing error icon"
	var icon_rect := icon.get_global_rect()
	var input_rect := input.get_global_rect()
	var text_rect := error.get_global_rect()
	if icon_rect.size != Vector2(20, 20) or absf(icon_rect.position.x - input_rect.end.x - 22.0) > 0.1:
		return "Error icon must sit 22 px to the right of the edit box"
	if not Vector2(text_rect.position.x, text_rect.end.y).is_equal_approx(Vector2(icon_rect.end.x, icon_rect.position.y)):
		return "Status BOTTOMLEFT must attach to the icon's TOPRIGHT"
	var output := OS.get_environment("GODOT_CHARCREATE_PROOF")
	if not output.is_empty():
		if DisplayServer.get_name() == "headless":
			return "A capture requires a rendered viewport"
		await RenderingServer.frame_post_draw
		var image := root.get_texture().get_image()
		if image == null or image.is_empty() or image.save_png(output.path_join("name-error.png")) != OK:
			return "Unable to capture name validation"
	print("Name error rect=%s icon=%s font_px=%d" % [text_rect, icon_rect, error.get_theme_font_size("font_size")])
	return ""
