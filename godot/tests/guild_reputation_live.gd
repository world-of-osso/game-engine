extends "res://tests/guild_control_live.gd"

## Both clients use Forever. Quest 332 and its two givers are from the Retail world DB.
const QUEST := 332
const QUEST_NAME := "Wine Shop Advert"
const BAR := "CommunitiesGuildFactionBar"
const STANDING := "CommunitiesGuildFactionStanding"
var earned := 0

func run_completion() -> void:
	var success := await run_reputation()
	if success:
		print("PASS GUILD_REPUTATION_LIVE role=", role, " skin=Forever earned=", earned)
		completion.case_done()
		client.free()
	completion.finish(success)

func run_reputation() -> bool:
	root.size = Vector2i(1920, 1080)
	Engine.max_fps = 30
	role = OS.get_environment("BANK_ROLE")
	skin = "Forever"
	sync_dir = OS.get_environment("BANK_SYNC")
	shots = OS.get_environment("BANK_SHOTS")
	var server := OS.get_environment("GODOT_TEST_SERVER")
	var account := OS.get_environment("BANK_ACCOUNT")
	assert(server.begins_with("127.0.0.1:") and not server.ends_with(":5000"), "Owned private server only")
	assert(role in ["a", "b"] and account.begins_with("fb_"), "Private fixture accounts only")
	assert(not sync_dir.is_empty() and not shots.is_empty(), "Owned fixture paths required")
	DirAccess.make_dir_recursive_absolute(shots)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	await wait_frames(30)
	var error: String = client.connect_account(server, account, PASSWORD, false)
	if error != "":
		return fail(error)
	if not await enter_world(OS.get_environment("BANK_CHARACTER")):
		return false
	if not completion.require(str(client.account_state().ui_skin) == "Forever", "Provision Forever in the private client options before starting"):
		return false
	return await prove_benefits()

# Character select uses its own layout. This fixture captures only in-world Forever.
func entry_diagnostic(_stage: String) -> bool:
	return true

func prove_benefits() -> bool:
	var stand := "Neutral" if role == "a" else "Friendly"
	var maximum := "3,000" if role == "a" else "6,000"
	if not await open_benefits() or not await prove_bar(stand, 0, maximum):
		return false
	if not await barrier("initial-standing"):
		return false
	if role == "a" and not await turn_in():
		return false
	if not await barrier("quest-committed"):
		return false
	if not shown(BAR) and not await open_benefits():
		return false
	if not await prove_bar(stand, earned, maximum) or not await save_bar():
		return false
	await press("GuildInfoTab")
	if not await wait_until(func(): return not shown(BAR), "bar hidden outside Benefits"):
		return false
	await press("CommunitiesGuildBenefitsTab")
	if not await prove_bar(stand, earned, maximum):
		return false
	if role == "b" and not await leave_guild():
		return false
	return await barrier("finished")

func open_benefits() -> bool:
	if not shown("CommunitiesGuildBenefitsTab"):
		await open_communities()
	if not await press_checked("CommunitiesGuildBenefitsTab"):
		return false
	return await wait_until(func(): return shown(BAR), "Guild reputation from owner snapshot")

func prove_bar(stand: String, value: int, maximum: String) -> bool:
	await move_pointer(Vector2.ZERO)
	if not await wait_until(func(): return text(STANDING) == stand, "Guild standing " + stand):
		return false
	await move_pointer(control(BAR).get_global_rect().get_center())
	var width := int(maximum.replace(",", ""))
	var label := "%d / %s" % [value, maximum]
	var progress := "Current: %d/%s (%d%%)" % [value, maximum, ceili(value * 100.0 / width)]
	return await wait_until(func(): return text(STANDING) == label and tooltip_shows(progress), "Guild hover " + progress)

func tooltip_shows(line: String) -> bool:
	var tooltip: Dictionary = client.tooltip_state()
	return tooltip.get("visible", false) and tooltip.get("title", "") == "Guild Reputation" and str(tooltip.get("lines", [])).contains(line)

func move_pointer(point: Vector2) -> void:
	var motion := InputEventMouseMotion.new()
	motion.position = point
	motion.global_position = point
	root.push_input(motion, true)
	Input.warp_mouse(point)
	await wait_frames(3)

func save_bar() -> bool:
	await RenderingServer.frame_post_draw
	var image := root.get_texture().get_image()
	return completion.require(image.get_size() == Vector2i(1920, 1080) and image.save_png(shots.path_join("forever-" + role + "-reputation.png")) == OK, "Full-HD Forever reputation capture")

func turn_in() -> bool:
	if not await open_giver("Renato Gallina", ["-8847.26", "614.98", "95.27"]):
		return false
	if not await press_checked("QuestFrameAcceptButton"):
		return false
	if not await wait_until(func(): return has_quest(), "Wine Shop Advert accepted"):
		return false
	if not await open_giver("Suzetta Gallina", ["-8883.88", "675.55", "100.26"]):
		return false
	if client.quest_state().page == "Progress" and not await press_checked("QuestFrameCompleteButton"):
		return false
	if not await press_checked("QuestFrameCompleteQuestButton"):
		return false
	return await wait_until(func(): return not has_quest() and find_earned_gain(), "real committed quest and reputation message")

func open_giver(npc: String, position: Array) -> bool:
	if not admin(["set-position", OS.get_environment("BANK_CHARACTER")] + position):
		return false
	if not await wait_until(func(): return mirrored(npc), "mirrored actor " + npc):
		return false
	var socket := "/tmp/game-engine-%d.sock" % OS.get_process_id()
	var cli := OS.get_environment("GAME_ENGINE_CLI")
	if OS.create_process(cli, ["--socket", socket, "quest", "interact", "--npc", npc]) <= 0:
		return fail("Failed to start fixture quest interaction")
	if not await wait_until(func(): return client.quest_state().get("npc_name", "") == npc, "interacting with " + npc):
		return false
	if client.quest_state().page == "Greeting":
		var index: int = Array(client.quest_state().greeting_quests).find(QUEST_NAME)
		if index < 0 or not await press_checked("QuestTitleButton%dText" % (index + 1)):
			return fail("Expected quest is not offered by " + npc)
	return await wait_until(func(): return client.quest_state().get("quest_id", 0) == QUEST, QUEST_NAME)

func mirrored(npc: String) -> bool:
	var units := client.get_node_or_null("WorldUnits")
	return units != null and units.get_children().any(func(unit): return unit.get_meta("unit_name", "") == npc)

func has_quest() -> bool:
	return Array(client.quest_state().log).any(func(quest): return quest.quest_id == QUEST)

func find_earned_gain() -> bool:
	for gain in [166, 167]:
		if Array(client.quest_state().system_lines).has("Reputation with Guild increased by %d." % gain):
			earned = gain
			return true
	return false

func leave_guild() -> bool:
	await press("CommunitiesFrameCloseButton")
	await tap(KEY_ENTER)
	if not await wait_until(func(): return shown("ChatFrame1EditBox"), "guild leave chat input"):
		return false
	await type_text("/gquit")
	await tap(KEY_ENTER)
	await open_communities()
	return await wait_until(func(): return shown("CommunitiesGuildFinderEntry") and not shown(BAR), "no reputation bar after leaving the guild")
