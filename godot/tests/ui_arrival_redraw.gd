extends SceneTree
## A RegistryUi host whose texture is still loading at its first projection draws the art
## once the file arrives. The fixture host is the only RegistryUi in the process, so only
## its own process callback can notice the arrival. Fails when the art never reaches the
## frame.

const ARRIVAL_WAIT_MS := 15000

func _initialize() -> void:
	call_deferred("run_test")

func run_test() -> void:
	root.size = Vector2i(1280, 720)
	var owner: Node = ClassDB.instantiate("RegistryUi")
	root.add_child(owner)
	var error: String = owner.show_arrival_redraw_fixture()
	if not error.is_empty():
		fail("fixture initialization: " + error)
		return
	var frame := owner.find_child("ArrivalTexture", true, false)
	if frame == null:
		fail("no ArrivalTexture node")
		return
	var shown := Time.get_ticks_msec()
	var deadline := shown + ARRIVAL_WAIT_MS
	while drawn_parts(frame) == 0 and Time.get_ticks_msec() < deadline:
		await process_frame
	if drawn_parts(frame) == 0:
		fail("art did not reach ArrivalTexture within %d ms; host processing=%s" % [
			ARRIVAL_WAIT_MS, owner.is_processing()])
		return
	print("UI_ARRIVAL_REDRAW_PASS drawn=%d after_ms=%d processing=%s" % [
		drawn_parts(frame), Time.get_ticks_msec() - shown, owner.is_processing()])
	quit(0)

## Visible TextureRect parts of `node` that hold art.
func drawn_parts(node: Node) -> int:
	var count := 1 if node is TextureRect and node.texture != null and node.is_visible_in_tree() else 0
	for child in node.get_children():
		count += drawn_parts(child)
	return count

func fail(message: String) -> void:
	push_error("UI_ARRIVAL_REDRAW_FAIL " + message)
	print("FIXTURE FAIL ", message)
	quit(1)
