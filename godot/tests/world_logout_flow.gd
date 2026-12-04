extends "res://tests/world_menu_flow.gd"

const LOGOUT_WAIT_MS := 25000

func run_test() -> void:
	root.size = Vector2i(1280, 720)
	var server := OS.get_environment("GODOT_TEST_SERVER")
	if not server.begins_with("127.0.0.1:") or server.ends_with(":0"):
		fail("Logout fixture requires its owned loopback endpoint")
		return
	var client: Node = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	if not await wait_screen(client, "Loading", 15000):
		return
	var token_path := ProjectSettings.globalize_path("user://auth_token." + server.replace(":", "_"))
	print("FIXTURE LOGOUT_TOKEN_PATH " + token_path)
	print("FIXTURE LOGOUT_LOADING")
	if not await wait_world(client):
		return
	var world := client.get_node_or_null("WorldUnits")
	var camera := client.get_node_or_null("WorldCamera")
	if world == null or camera == null:
		fail("Native world and camera missing")
		return

	if not await wait_story_count(client, 13):
		return
	print("FIXTURE LOGOUT_DEATH_READY")
	if not await death_escape_opens_menu(client):
		return
	print("FIXTURE LOGOUT_DEATH_ESCAPE")
	await wait_frames(30)

	print("FIXTURE LOGOUT_COMBAT_TRUE")
	await wait_frames(70)
	if not await open_logout_menu(client):
		return
	await click_menu_action(client, "MenuBtnLogout")
	await wait_frames(8)
	if not menu_authored(client) or countdown(client) != "" or client.account_state().screen != "InWorld":
		fail("Combat logout did not leave menu open without countdown")
		return
	print("FIXTURE LOGOUT_COMBAT_BLOCKED")
	print("FIXTURE LOGOUT_COMBAT_FALSE")
	await wait_frames(70)
	await click_menu_action(client, "MenuBtnResume")
	if not await wait_menu_closed(client, null):
		return

	print("FIXTURE LOGOUT_REST_TRUE")
	await wait_frames(40)
	print("FIXTURE LOGOUT_REST_NONE")
	await wait_frames(40)
	if not await open_logout_menu(client):
		return
	await click_menu_action(client, "MenuBtnLogout")
	if not await wait_countdown(client):
		return
	if not await wait_menu_closed(client, null):
		return
	if not countdown_layout(client):
		fail("Countdown layout/text did not match authored original")
		return
	if OS.get_environment("GODOT_TEST_VISUAL") == "1":
		await RenderingServer.frame_post_draw
		var path := ProjectSettings.globalize_path("res://../data/diagnostics/godot-conversion/logout-countdown.png")
		if DirAccess.make_dir_recursive_absolute(path.get_base_dir()) != OK:
			fail("Could not create logout screenshot directory")
			return
		if root.get_texture().get_image().save_png(path) != OK:
			fail("Could not capture logout countdown")
			return
	print("FIXTURE LOGOUT_COUNTDOWN")
	push_key(KEY_W, true)
	await wait_frames(12)
	push_key(KEY_W, false)
	if not await wait_countdown_hidden(client):
		return
	print("FIXTURE LOGOUT_CANCELLED")
	await wait_frames(20)
	if not await open_logout_menu(client):
		return
	await click_menu_action(client, "MenuBtnLogout")
	if not await wait_countdown(client):
		return
	var original := countdown_seconds(client)
	await create_timer(2.5).timeout
	if not await open_logout_menu(client):
		return
	await click_menu_action(client, "MenuBtnLogout")
	await wait_frames(5)
	if countdown_seconds(client) >= original or countdown_seconds(client) <= 0:
		fail("Repeated logout reset or lost original countdown: %s -> %s" % [original, countdown(client)])
		return
	print("FIXTURE LOGOUT_REPEATED")
	if not await wait_screen(client, "CharacterSelect", LOGOUT_WAIT_MS):
		return
	if client.account_state().world_attached or countdown(client) != "":
		fail("Countdown logout retained world or left overlay active")
		return
	print("FIXTURE LOGOUT_EXPIRED")
	if not await wait_roster_visible(client):
		return
	var ui := client.get_node_or_null("CharacterSelectUI")
	# This fixture's roster puts the unequipped character first; select Input Fixture.
	var card = ui.find_child("CharCard_1", true, false) if ui != null else null
	if not card is Control:
		fail("Relogin roster missing Input Fixture card")
		return
	await click(card)
	await wait_frames(2)
	if not await wait_roster_visible(client):
		return
	var enter = ui.find_child("EnterWorld", true, false) if ui != null else null
	if not enter is Button:
		fail("Relogin roster missing Enter World")
		return
	await click(enter)
	if not await wait_screen(client, "Loading", 15000):
		return
	print("FIXTURE LOGOUT_RELOADING")
	if not await wait_world(client):
		return
	if not await wait_story_count(client, 0):
		return
	print("FIXTURE LOGOUT_REST_TRUE_FINAL")
	await wait_frames(50)
	if not await open_logout_menu(client):
		return
	await click_menu_action(client, "MenuBtnLogout")
	if not await wait_screen(client, "CharacterSelect", MENU_WAIT_MS) or countdown(client) != "" or client.account_state().world_attached:
		fail("Rest-area logout did not return immediately to character select")
		return
	print("FIXTURE LOGOUT_REST_DONE")
	if not await wait_roster_visible(client):
		return
	ui = client.get_node_or_null("CharacterSelectUI")
	card = ui.find_child("CharCard_1", true, false) if ui != null else null
	enter = ui.find_child("EnterWorld", true, false) if ui != null else null
	if not card is Control or not enter is Button:
		fail("Prestige reset fixture needs its authenticated roster")
		return
	await click(card)
	await wait_frames(2)
	if not await wait_roster_visible(client):
		return
	await click(enter)
	if not await wait_screen(client, "Loading", 15000):
		return
	print("FIXTURE LOGOUT_PRESTIGE_RELOADING")
	if not await wait_world(client):
		return
	print("FIXTURE LOGOUT_PRESTIGE_READY")
	if not await wait_screen(client, "CharacterSelect", MENU_WAIT_MS):
		return
	var stable_until := Time.get_ticks_msec() + 18000
	while Time.get_ticks_msec() < stable_until:
		if client.account_state().screen != "CharacterSelect" or client.account_state().world_attached:
			fail("Prestige reset retained or re-entered the character world")
			return
		await process_frame
	print("FIXTURE LOGOUT_DONE")
	quit(0)

func wait_story_count(client: Node, expected: int) -> bool:
	var deadline := Time.get_ticks_msec() + MENU_WAIT_MS
	var expected_text := "%d/30 Zombies killed in Goldshire" % expected
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var line := client.find_child("ScenarioCriteria0Text", true, false) as Label
		if line != null and line.is_visible_in_tree() and line.text == expected_text:
			return true
	fail("Scenario tracker did not replace its copy-scoped count with: " + expected_text)
	return false

func wait_roster_visible(client: Node) -> bool:
	var deadline := Time.get_ticks_msec() + WORLD_WAIT_MS
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var ui := client.get_node_or_null("CharacterSelectUI")
		var card := ui.find_child("CharCard_1", true, false) as Control if ui != null else null
		var enter := ui.find_child("EnterWorld", true, false) as Button if ui != null else null
		if card != null and enter != null and card.is_visible_in_tree() and enter.is_visible_in_tree():
			return true
	fail("Authenticated character scene did not reveal its roster: " + str(client.account_state()))
	return false

func death_escape_opens_menu(client: Node) -> bool:
	var deadline := Time.get_ticks_msec() + MENU_WAIT_MS
	while Time.get_ticks_msec() < deadline:
		await process_frame
		if death_popup_visible(client):
			break
	if not death_popup_visible(client):
		fail("Authoritative Dead snapshot did not show DEATH")
		return false
	push_key(KEY_ESCAPE, true)
	await process_frame
	push_key(KEY_ESCAPE, false)
	if not await wait_menu(client) or not menu_authored(client):
		fail("DEATH Escape did not open authored Game Menu")
		return false
	if not death_popup_visible(client):
		fail("DEATH Escape closed the death popup")
		return false
	await click_menu_action(client, "MenuBtnResume")
	return await wait_menu_closed(client, null)

func death_popup_visible(client: Node) -> bool:
	var popup := client.find_child("StaticPopup1Text", true, false) as Label
	return popup != null and popup.is_visible_in_tree() and popup.text == "You have died. Release to the nearest graveyard?"

func open_logout_menu(client: Node) -> bool:
	push_key(KEY_ESCAPE, true)
	await process_frame
	push_key(KEY_ESCAPE, false)
	if not await wait_menu(client) or not menu_authored(client):
		fail("InWorld Escape did not open authored game menu")
		return false
	return true

func wait_frames(count: int) -> void:
	for frame in range(count):
		await process_frame

func countdown(client: Node) -> String:
	var overlay := client.get_node_or_null("LogoutOverlay") as CanvasLayer
	if overlay == null or not overlay.visible:
		return ""
	var label := overlay.get_node_or_null("Panel/Countdown") as Label
	return label.text if label != null else ""

func countdown_seconds(client: Node) -> int:
	var text := countdown(client)
	return int(text.trim_prefix("Logging out in ").get_slice("s", 0)) if text.begins_with("Logging out in ") else -1

func wait_countdown(client: Node) -> bool:
	var deadline := Time.get_ticks_msec() + MENU_WAIT_MS
	while Time.get_ticks_msec() < deadline:
		await process_frame
		if countdown_seconds(client) > 0:
			return true
	fail("Authored logout countdown missing")
	return false

func wait_countdown_hidden(client: Node) -> bool:
	var deadline := Time.get_ticks_msec() + MENU_WAIT_MS
	while Time.get_ticks_msec() < deadline:
		await process_frame
		if countdown(client) == "":
			return true
	fail("Movement did not cancel logout countdown")
	return false

func countdown_layout(client: Node) -> bool:
	var overlay := client.get_node_or_null("LogoutOverlay") as CanvasLayer
	var panel := overlay.get_node_or_null("Panel") as Control
	var label := overlay.get_node_or_null("Panel/Countdown") as Label
	return panel != null and label != null and absf(panel.size.x - 340.0) < 1.0 and absf(panel.position.x - 470.0) < 1.0 and absf(panel.position.y + panel.size.y - 600.0) < 1.0 and label.get_theme_font_size("font_size") == 24 and label.get_theme_color("font_color") == Color(1, 0.82, 0.52) and countdown(client).ends_with("s\nMove to cancel")
