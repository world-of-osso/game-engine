extends "res://tests/frame_benchmark.gd"

const CharacterSelectReveal = preload("res://tests/character_select_reveal.gd")

func enter_world(character: String) -> bool:
	var deadline := Time.get_ticks_msec() + 60000
	var ui: Node
	var survival_button: Control
	var open_attempted := false
	while Time.get_ticks_msec() < deadline:
		await process_frame
		if client.account_state().screen != "CharacterSelect":
			continue
		ui = client.get_node_or_null("CharacterSelectUI")
		if ui == null:
			continue
		survival_button = ui.find_child("GameModeButton_100001", true, false) as Control
		if survival_button != null and survival_button.is_visible_in_tree():
			break
		var drawer := ui.find_child("GameModeDrawer", true, false) as Control
		if (drawer == null or not drawer.is_visible_in_tree()) and not open_attempted:
			var mode_tab := ui.find_child("CharSelectModeTab", true, false) as Control
			if mode_tab != null and mode_tab.is_visible_in_tree():
				open_attempted = true
				await click(mode_tab)
	if survival_button == null or not survival_button.is_visible_in_tree():
		fail("Survival mode button did not appear: " + str(client.account_state()))
		return false
	await click(survival_button)
	if not await CharacterSelectReveal.wait_for_reveal(self, client, "CharCard_0", character):
		fail("Survival character list did not reveal " + character + ": " + str(client.account_state()))
		return false
	return await super.enter_world(character)
