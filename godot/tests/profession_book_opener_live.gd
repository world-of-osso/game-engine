extends "res://tests/bank_live.gd"

## The learned opener on the Retail-style profession book must load the recipe list.
## Use an owned Forever account on the private UDP5851 server only.
const PRIVATE_SERVER := "127.0.0.1:5851"
const LEATHERWORKING_OPENER := 2108

func run_test() -> void:
	root.size = Vector2i(1920, 1080)
	root.content_scale_size = Vector2i(1920, 1080)
	root.content_scale_mode = Window.CONTENT_SCALE_MODE_VIEWPORT
	role = "opener"
	shots = OS.get_environment("BANK_SHOTS")
	var endpoint := OS.get_environment("GODOT_TEST_SERVER")
	var account := OS.get_environment("BANK_ACCOUNT")
	var admin := OS.get_environment("GAME_SERVER_ADMIN")
	if endpoint != PRIVATE_SERVER or not account.begins_with("fb_forever_atlas_"):
		fail("Profession opener proof requires an owned Forever account on private UDP5851")
		return
	if shots.is_empty() or admin.is_empty():
		fail("BANK_SHOTS and GAME_SERVER_ADMIN are required")
		return
	DirAccess.make_dir_recursive_absolute(shots)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	if not await wait_until(func(): return not client.account_state().assets_starting, "asset startup"):
		return
	var error = client.connect_account(endpoint, account, PASSWORD, false)
	if error != "":
		fail("connect: " + error)
		return
	if not await enter_world(OS.get_environment("BANK_CHARACTER")):
		return
	Engine.max_fps = 60
	if client.account_state().ui_skin != "Forever":
		fail("Profession opener proof requires the Forever UI skin")
		return
	var output := []
	var code := OS.execute(admin, ["learn-spell", OS.get_environment("BANK_CHARACTER"), str(LEATHERWORKING_OPENER)], output, true)
	if code != 0:
		fail("Admin could not learn Leatherworking opener: " + " ".join(output))
		return
	print("OPENER_SETUP ", " ".join(output))
	await wait_frames(60)
	if not shown("ProfessionsBookFrame"):
		await tap(KEY_K)
	if not await wait_until(func(): return shown("ProfessionsBookPrimary0SpellButton"), "learned profession opener button"):
		return
	await capture("1-profession-book")
	await press("ProfessionsBookPrimary0SpellButton")
	if not await wait_until(func(): return shown("ProfessionsSearchBox") and shown("ProfessionsQuantity"), "recipe list after selecting the opener"):
		return
	await capture("2-recipe-list")
	for name in ["ProfessionsOutputBorder", "ProfessionsQuantityDecrease", "ProfessionsQuantityIncrease", "ProfessionCategory0Left", "ProfessionCategory0Middle", "ProfessionCategory0Right"]:
		var frame := control(name)
		if frame != null and frame.is_visible_in_tree():
			print("ATLAS_CROP_RECT ", name, " ", frame.get_global_rect())
	print("FIXTURE PROFESSION_BOOK_OPENER_LIVE_DONE")
	client.free()
	quit(0)
