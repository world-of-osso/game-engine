extends SceneTree

# --screen charcreate-customize; no server or create request.
var client: Node
var ui: Node


func _initialize() -> void:
	call_deferred("run")


func run() -> void:
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var deadline := Time.get_ticks_msec() + 60000
	while Time.get_ticks_msec() < deadline:
		await process_frame
		ui = client.get_node_or_null("CharacterCreateUI")
		if shown("CharCreateNameInput"):
			break
	if not shown("CharCreateNameInput"):
		finish("Customize did not open offline")
		return
	var name_input := ui.find_child("CharCreateNameInput", true, false) as LineEdit
	name_input.grab_focus()
	name_input.text = "Draftname"
	name_input.text_changed.emit(name_input.text)
	await process_frame
	if not name_input.has_focus() or name_input.text != "Draftname":
		finish("The populated native edit box must own focus before Escape")
		return
	await escape(true)
	if not shown("CharCreateNext") or shown("CharCreateNameInput"):
		finish("Escape from the focused name box must return to race/class")
		return
	await escape(true, true)
	if not shown("CharCreateNext"):
		finish("Holding Escape must not cancel a second step")
		return
	await escape(false)
	(ui.find_child("CharCreateNext", true, false) as Button).pressed.emit()
	await process_frame
	await process_frame
	if not shown("CharCreateNameInput") or ui.frame_text("CharCreateNameInput") != "Draftname":
		finish("Escape, like Back, must preserve the name draft")
		return
	name_input = ui.find_child("CharCreateNameInput", true, false) as LineEdit
	name_input.release_focus()
	await escape(true)
	await escape(false)
	if not shown("CharCreateNext"):
		finish("Escape from unfocused Customize must return to race/class")
		return
	await escape(true)
	await escape(false)
	if client.account_state().screen != "CharacterSelect":
		finish("Escape from race/class must return to character select")
		return
	# The canopy and roster reveal after the preview scene is ready.
	deadline = Time.get_ticks_msec() + 30000
	while Time.get_ticks_msec() < deadline:
		var roster := client.get_node_or_null("CharacterSelectUI") as CanvasLayer
		if roster != null and roster.visible:
			finish("")
			return
		await process_frame
	finish("Character select did not reveal after Escape")


func shown(name: String) -> bool:
	var node := ui.find_child(name, true, false) as CanvasItem if ui != null else null
	return node != null and node.is_visible_in_tree()


func escape(pressed: bool, echo := false) -> void:
	var key := InputEventKey.new()
	key.keycode = KEY_ESCAPE
	key.physical_keycode = KEY_ESCAPE
	key.pressed = pressed
	key.echo = echo
	root.push_input(key)
	await process_frame
	await process_frame


func finish(error: String) -> void:
	if error.is_empty():
		print("PASS: Escape backs out with/without name focus, ignores echo, preserves the draft, then opens the roster")
		print("ALL_CASES_DONE 1/1")
	else:
		push_error(error)
	client.queue_free()
	quit(0 if error.is_empty() else 1)
