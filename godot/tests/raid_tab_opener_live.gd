extends "res://tests/bank_live.gd"

## Private loopback realm and disposable account. In the owned XDG config, bind
## ToggleRaidTab to F6. Run with RAID_TAB_SAVES=empty or present for the account.
const RAID := "RaidFrameRaidInfoButton"
const INFO := "RaidInfoFrame"
const SOCIAL := "FriendsFrame"
const FRIENDS := "FriendsFrameAddFriendButton"

func run_test() -> void:
	var endpoint := OS.get_environment("GODOT_TEST_SERVER")
	var account := OS.get_environment("RAID_TAB_ACCOUNT")
	var mode := OS.get_environment("RAID_TAB_SAVES")
	if not endpoint.begins_with("127.0.0.1:") or endpoint == "127.0.0.1:5000" or not account.begins_with("fb_raid_tab_") or mode not in ["empty", "present"]:
		fail("Use a private loopback realm, an fb_raid_tab_* account and RAID_TAB_SAVES=empty or present")
		return
	root.size = Vector2i(1280, 720)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	if not await wait_until(func(): return not client.account_state().assets_starting, "asset startup"):
		return
	var error: String = client.connect_account(endpoint, account, OS.get_environment("RAID_TAB_PASSWORD"), false)
	if not error.is_empty():
		fail(error)
		return
	if not await enter_world(OS.get_environment("RAID_TAB_CHARACTER")):
		return
	if client.account_state().ui_skin != "Forever":
		fail("Expected Forever")
		return
	if not await check_raid_binding() or not await check_raid_info(mode == "present"):
		return
	print("RAID_TAB_OPENER_PASS %s saves=%d" % [mode, client.raid_difficulty_state().saved_count])
	client.free()
	quit(0)

func check_raid_binding() -> bool:
	await tap(KEY_F6)
	if not await wait_until(func(): return shown(RAID) and not shown(INFO), "F6 opens Social directly to Raid"):
		return false
	await tap(KEY_F6)
	if not await wait_until(func(): return not shown(SOCIAL), "F6 closes Social when Raid is selected"):
		return false
	await tap(KEY_O)
	if not await wait_until(func(): return shown(FRIENDS) and not shown(RAID), "O opens Friends, not Raid"):
		return false
	await tap(KEY_F6)
	if not await wait_until(func(): return shown(RAID) and not shown(FRIENDS), "F6 switches open Social from Friends to Raid"):
		return false
	await tap(KEY_O)
	return await wait_until(func(): return not shown(SOCIAL), "O closes Social from Raid")

func check_raid_info(expect_saves: bool) -> bool:
	await tap(KEY_O)
	if not await wait_until(func(): return shown(FRIENDS), "Friends before clicking Raid"):
		return false
	await press("FriendsFrameTab3")
	if not await wait_until(func(): return shown(RAID), "Raid tab click"):
		return false
	if expect_saves and not await wait_until(func(): return client.raid_difficulty_state().saved_count > 0, "server raid-lock snapshot"):
		return false
	await press(RAID)
	if expect_saves:
		if not await wait_until(func(): return shown(RAID) and shown(INFO), "Raid Info button opens side panel"):
			return false
		await press(RAID)
		if not await wait_until(func(): return shown(RAID) and not shown(INFO), "Raid Info button toggles side panel closed"):
			return false
	elif shown(INFO) or client.raid_difficulty_state().saved_count != 0:
		return fail("The empty account must not open Raid Info from the button")
	await tap(KEY_O)
	await tap(KEY_ENTER)
	await type_text("/raidinfo")
	await tap(KEY_ENTER)
	if not await wait_until(func(): return shown(RAID) and shown(INFO), "/raidinfo opens both Raid and Raid Info"):
		return false
	if text("RaidInfoFrameTitleText") != "Raid Information":
		return fail("Raid Info must display the Raid Information title")
	var social_rect := control(SOCIAL).get_global_rect()
	var info_rect := control(INFO).get_global_rect()
	if info_rect.position.x < social_rect.end.x or not is_equal_approx(info_rect.position.y, social_rect.position.y):
		return fail("Raid Info must align with the top edge to the right of Social")
	var output := OS.get_environment("RAID_TAB_SCREENSHOT")
	if not output.is_empty():
		await RenderingServer.frame_post_draw
		var result := root.get_texture().get_image().save_png(output)
		if result != OK:
			return fail("Could not save screenshot to %s: %s" % [output, error_string(result)])
	return await check_close_paths()

func check_close_paths() -> bool:
	await press("RaidInfoFrameCloseButton")
	if not await wait_until(func(): return shown(RAID) and not shown(INFO), "close button leaves Social on Raid"):
		return false
	await tap(KEY_ENTER)
	await type_text("/raidinfo")
	await tap(KEY_ENTER)
	if not await wait_until(func(): return shown(INFO), "reopen Raid Info"):
		return false
	await press("FriendsFrameTab1")
	if not await wait_until(func(): return shown(FRIENDS) and not shown(INFO), "selecting Friends dismisses Raid Info"):
		return false
	await tap(KEY_ENTER)
	await type_text("/raidinfo")
	await tap(KEY_ENTER)
	if not await wait_until(func(): return shown(RAID) and shown(INFO), "/raidinfo switches existing Social to Raid"):
		return false
	await tap(KEY_ESCAPE)
	return await wait_until(func(): return not shown(SOCIAL) and not shown(INFO), "Escape closes both windows")
