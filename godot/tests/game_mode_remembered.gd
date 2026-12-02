extends "res://tests/survival_spellbook_live.gd"

# Run on an isolated loopback realm with one Standard character named Modeoak.
# First pass creates the survivor and logs out; second pass is a fresh saved-token
# process that switches back to Standard; final fresh process verifies Standard.
const ROSTER := "CharacterSelectUI"
const SURVIVOR := "Modewren"
const STANDARD_CHAR := "Modeoak"

func run_test() -> void:
	root.size = Vector2i(1600, 900)
	var phase := OS.get_environment("MODE_PROOF_PHASE")
	if phase == "logout":
		if not await connect_fixture():
			return
		if not await choose_mode("GameModeButton_8") or not await wait_roster(STANDARD_CHAR, false):
			return
		if not await choose_mode(SURVIVAL_MODE_BUTTON):
			return
		if not await prepare_survivor():
			return
		await click_control(shown_control(ROSTER, "EnterWorld"), MOUSE_BUTTON_LEFT)
		if not await until(func():
			var state: Dictionary = client.account_state()
			return state.screen == "InWorld" and state.gameplay_input_allowed and state.ui_skin == "Forever",
			"playable Survival world", WORLD_WAIT_MS):
			return
		await tap(KEY_ESCAPE)
		if not await until(func(): return shown_control("GameMenuUI", "MenuBtnLogout") != null, "Game Menu"):
			return
		await click_control(shown_control("GameMenuUI", "MenuBtnLogout"), MOUSE_BUTTON_LEFT)
		if not await wait_roster(SURVIVOR):
			return
		if client.account_state().world_attached:
			fail("Logout retained the world")
			return
		# Manual character-select glue defaults to Modern. The requested Forever
		# capture uses the existing art-only preview after the roster assertion.
		var error: String = client.preview_world_skin(true)
		if not error.is_empty() or client.account_state().ui_skin != "Forever":
			fail("Could not display the Forever capture: " + error)
			return
		await frames(30)
		if not await save_crop(Rect2(Vector2.ZERO, Vector2(root.size)), "forever-survival-after-logout-3x.png"):
			return
	elif phase in ["switch", "standard"]:
		# Pass --screen charselect --server <private loopback realm> for these phases.
		client = load("res://scenes/client.tscn").instantiate()
		root.add_child(client)
		var expected := SURVIVOR if phase == "switch" else STANDARD_CHAR
		if not await wait_roster(expected):
			return
		if phase == "switch":
			if not await choose_mode("GameModeButton_8") or not await wait_roster(STANDARD_CHAR, false):
				return
	else:
		fail("Invalid MODE_PROOF_PHASE")
		return
	print("PASS GAME_MODE_REMEMBERED ", phase)
	client.free()
	quit(0)

func choose_mode(button: String) -> bool:
	if shown_control(ROSTER, button) == null:
		await click_control(shown_control(ROSTER, "CharSelectModeTab"), MOUSE_BUTTON_LEFT)
	if not await until(func(): return shown_control(ROSTER, button) != null, button):
		return false
	await click_control(shown_control(ROSTER, button), MOUSE_BUTTON_LEFT)
	return true

func prepare_survivor() -> bool:
	if not await until(func():
		var selected := shown_control(ROSTER, "CharSelectCharacterName") as Label
		return client.account_state().character_count == 0 or (selected != null and selected.text == SURVIVOR),
		"Survival roster"):
		return false
	if client.account_state().character_count == 1:
		return await wait_roster(SURVIVOR)
	await click_control(shown_control(ROSTER, "CreateChar"), MOUSE_BUTTON_LEFT)
	var host := "CharacterCreateUI"
	if not await until(func(): return shown_control(host, "SurvivalBackground_Militia") != null, "Survival background picker", WORLD_WAIT_MS):
		return false
	await click_control(shown_control(host, "SurvivalBackground_Militia"), MOUSE_BUTTON_LEFT)
	await click_control(shown_control(host, "CharCreateNext"), MOUSE_BUTTON_LEFT)
	if not await until(func(): return shown_control(host, "CharCreateNameInput") != null, "Customize"):
		return false
	var field := shown_control(host, "CharCreateNameInput") as LineEdit
	field.text = SURVIVOR
	field.text_changed.emit(SURVIVOR)
	await frames(3)
	await click_control(shown_control(host, "CharCreateButton"), MOUSE_BUTTON_LEFT)
	return await wait_roster(SURVIVOR)

func wait_roster(expected: String, reject_other := true) -> bool:
	var deadline := Time.get_ticks_msec() + WORLD_WAIT_MS
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var state: Dictionary = client.account_state()
		if state.screen != "CharacterSelect":
			continue
		var card := shown_control(ROSTER, "CharCard_0")
		var selected := shown_control(ROSTER, "CharSelectCharacterName") as Label
		if card == null or selected == null:
			continue
		if selected.text != expected:
			if reject_other:
				fail("Wrong roster revealed: " + selected.text + "; expected " + expected)
				return false
			continue
		if state.character_count != 1:
			fail("Wrong roster count: " + str(state))
			return false
		return true
	fail("No visible roster for " + expected)
	return false
