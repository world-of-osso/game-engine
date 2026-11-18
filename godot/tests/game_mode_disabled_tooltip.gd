extends RefCounted

# Use GameClient's real pointer/GlueTooltip route. The live realm still owns the session;
# the existing drawer preview supplies a disabled record, which the private realm cannot host.
static func check(tree: SceneTree, client: Node) -> String:
	if client.account_state().screen != "CharacterSelect":
		return "Character select is not active"
	var ui := client.get_node("CharacterSelectUI")
	var error: String = ui.set_game_mode_preview_state("disabled")
	if not error.is_empty():
		return error
	await frames(tree, 2)
	var button := ui.find_child("GameModeButton_100001", true, false) as Control
	if button == null or not button.is_visible_in_tree():
		return "The disabled Survival mode is not visible"
	move(tree, button.get_global_rect().get_center() + Vector2(40, 0))
	await frames(tree, 5)
	var title := client.find_child("TooltipTitle", true, false) as Label
	if title == null or not title.is_visible_in_tree():
		return "GameClient did not show the disabled Survival tooltip"
	if title.text != "This game mode is temporarily unavailable.":
		return "Unexpected disabled Survival tooltip: " + title.text
	move(tree, Vector2(40, tree.root.get_visible_rect().size.y / 2.0))
	await frames(tree, 5)
	if is_instance_valid(title) and title.is_visible_in_tree():
		return "GameClient kept the tooltip after the pointer left the button"
	print("PASS: GameClient shows only the hovered disabled mode's GlueTooltip")
	return ""

static func move(tree: SceneTree, point: Vector2) -> void:
	var event := InputEventMouseMotion.new()
	event.position = point
	tree.root.push_input(event, true)

static func frames(tree: SceneTree, count: int) -> void:
	for index in range(count):
		await tree.process_frame
