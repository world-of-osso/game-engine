extends "res://tests/unitrank_live.gd"

# Captures the live Forever ChallengesFrame from a private, updated server.
# GODOT_TEST_SERVER must be 127.0.0.1:5997; MPLUS_ACCOUNT, MPLUS_CHARACTER and
# MPLUS_PAGE_RUN must identify a level-90 character with a current keystone and a season best.
var run_dir := ""

func run_test() -> void:
	root.size = Vector2i(1280, 720)
	Engine.max_fps = 30
	run_dir = OS.get_environment("MPLUS_PAGE_RUN")
	shots = run_dir.trim_suffix("/") + "/"
	character = OS.get_environment("MPLUS_CHARACTER")
	var account := OS.get_environment("MPLUS_ACCOUNT")
	if OS.get_environment("GODOT_TEST_SERVER") != "127.0.0.1:5997" or not account.begins_with("fb_") or character.is_empty() or run_dir.is_empty():
		fail("Private 127.0.0.1:5997, fb_* account, character and output directory are required")
		return
	DirAccess.make_dir_recursive_absolute(run_dir)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var error = client.connect_account("127.0.0.1:5997", account, PASSWORD, false)
	if error != "":
		fail("Mythic+ page login: " + error)
		return
	if not await enter_world():
		return
	if str(client.account_state().ui_skin) != "Forever":
		fail("Challenges capture must use Forever skin: " + str(client.account_state()))
		return
	var challenge := await wait_for_current_key()
	if challenge.is_empty():
		return

	for pressed in [true, false]:
		push_key(KEY_I, pressed)
		await process_frame
	var finder: Control
	var tab_deadline := Time.get_ticks_msec() + 10000
	while Time.get_ticks_msec() < tab_deadline:
		finder = control("FollowerDungeonUI", "PVEFrameTab3")
		if finder != null and finder.is_visible_in_tree():
			break
		await process_frame
	if finder == null or not finder.is_visible_in_tree():
		fail("Level-90 Challenges tab did not appear")
		return
	await click(finder)
	if not await wait_for_challenges_page():
		return
	var key_label := control("FollowerDungeonUI", "ChallengesCurrentKeystoneLevel")
	if key_label == null or not str(key_label.get("text")).contains("Current Keystone +"):
		fail("Current Keystone row did not render: " + str(challenge))
		return
	var affix_count := 0
	for index in range(1, 10):
		var affix := control("FollowerDungeonUI", "ChallengesAffix%d" % index)
		if affix != null and affix.is_visible_in_tree():
			affix_count += 1
	if affix_count == 0:
		fail("Server page has no visible current-week affixes")
		return
	var best_levels := []
	for index in range(1, 10):
		var best := control("FollowerDungeonUI", "ChallengesDungeonIcon%dHighestLevel" % index)
		if best != null and best.is_visible_in_tree():
			best_levels.append(str(best.get("text")))
	if best_levels.is_empty():
		fail("Server page has no completed current-season dungeon best")
		return
	var score := control("FollowerDungeonUI", "ChallengesDungeonScore")
	print("FIXTURE MYTHIC_PLUS_PAGE skin=Forever character=", character,
		" key=", str(key_label.get("text")), " affixes=", affix_count,
		" best_levels=", best_levels,
		" score=", str(score.get("text")) if score != null else "blank")
	await capture("01-group-finder-challenges.png")
	var snapshot: Variant = JSON.parse_string(client.challenge_state())
	var file := FileAccess.open(shots + "state.json", FileAccess.WRITE)
	file.store_string(JSON.stringify({"account": client.account_state(), "challenge": snapshot,
		"key": key_label.get("text"), "affix_count": affix_count, "best_levels": best_levels,
		"score": score.get("text") if score != null else null}))
	file.close()
	print("FIXTURE MYTHIC_PLUS_PAGE_DONE")
	client.free()
	quit(0)

func wait_for_current_key() -> Dictionary:
	var deadline := Time.get_ticks_msec() + 15000
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var state = JSON.parse_string(client.challenge_state())
		if state is Dictionary and state.get("keys", []).size() > 0:
			return state
	fail("Server did not provide a current keystone: " + client.challenge_state())
	return {}

func wait_for_challenges_page() -> bool:
	var deadline := Time.get_ticks_msec() + 15000
	while Time.get_ticks_msec() < deadline:
		await process_frame
		var error := control("FollowerDungeonUI", "ChallengesPageError")
		if error != null and error.is_visible_in_tree():
			fail("Challenges page error: " + str(error.get("text")))
			return false
		if control("FollowerDungeonUI", "ChallengesDungeonIcon1") != null:
			return true
	fail("Server did not provide the ChallengesFrame page snapshot")
	return false
