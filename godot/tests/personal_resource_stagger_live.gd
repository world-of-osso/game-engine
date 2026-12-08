extends "res://tests/personal_resource_display_live.gd"

## Run against an owned server with a level-10+ Monk and a reachable hostile.
## Uses the base fixture's GODOT_TEST_SERVER, PRD_ACCOUNT, PRD_SHOTS and fbtest password.
## PRD_ATTACKER names the creature (defaults to Blackrock Worg).

const BREWMASTER := 268
const STAGGER := 115069
const STAGGER_NODE := "TalentNode109827Entry136086Spell115069Button"
const PROVOKE := 115546
const TIGER_PALM := 100780
const ALTERNATE := "PersonalResourceDisplayAlternatePowerBar"
const FILL := ALTERNATE + "Fill"

func run_test() -> void:
	root.size = Vector2i(1280, 720)
	var server := OS.get_environment("GODOT_TEST_SERVER")
	var account := OS.get_environment("PRD_ACCOUNT")
	shots = OS.get_environment("PRD_SHOTS")
	if server == "" or account == "" or shots == "":
		fail("GODOT_TEST_SERVER, PRD_ACCOUNT and PRD_SHOTS are required")
		return
	DirAccess.make_dir_recursive_absolute(shots)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	if not await wait_until(func(): return not client.account_state().assets_starting, 180000, "asset startup"):
		return
	var error: String = client.connect_account(server, account, PASSWORD, false)
	if error != "":
		fail(error)
		return
	if not await enter_world() or not await select_brewmaster() or not await enable_option():
		return
	local_id = client.account_state().local_player_id
	if not await wait_until(func(): return visible(ALTERNATE) and not visible(FILL), 5000, "empty Stagger bar"):
		return
	await capture("01-stagger-empty.png")
	if not await take_stagger_damage():
		return
	await move_mouse(control("UnitFramesUI", ALTERNATE).get_global_rect().get_center())
	if not visible(FILL):
		fail("Stagger drained before the screenshot")
		return
	var bar := control("UnitFramesUI", ALTERNATE).get_global_rect()
	var fill := control("UnitFramesUI", FILL).get_global_rect()
	if fill.size.x <= 0.0 or fill.size.x > bar.size.x:
		fail("Bad Stagger fill: %s of %s" % [fill.size.x, bar.size.x])
		return
	print("FIXTURE STAGGER skin=Forever spec=268 target=%s fill_px=%.4f bar_px=%.4f" % [client.target_state().target_name, fill.size.x, bar.size.x])
	await capture("02-stagger-in-combat.png")
	if not FileAccess.file_exists(shots.path_join("02-stagger-in-combat.png")):
		return
	print("FIXTURE PRD_STAGGER_LIVE_DONE")
	client.free()
	quit(0)

func select_brewmaster() -> bool:
	if not await wait_until(func(): return not client.spells_state().known.is_empty(), 10000, "received spells"):
		return false
	if int(client.spells_state().spec) != BREWMASTER:
		var error: String = client.set_specialization(BREWMASTER)
		if error != "":
			fail(error)
			return false
		if not await wait_until(func(): return client.spells_state().spec == BREWMASTER, 10000, "Brewmaster specialization"):
			return false
	var learned := func(): return client.spells_state().known.has(STAGGER)
	if learned.call():
		return true
	await press(KEY_N)
	if not await wait_until(func(): return control_visible("SpellBookUI", STAGGER_NODE), 10000, "Stagger talent node"):
		return false
	await click(control("SpellBookUI", STAGGER_NODE))
	await click(control("SpellBookUI", "TalentApply"))
	if not await wait_until(learned, 10000, "learned Stagger talent"):
		return false
	await press(KEY_N)
	return true

func take_stagger_damage() -> bool:
	var attacker := OS.get_environment("PRD_ATTACKER")
	if attacker == "":
		attacker = MOB
	var deadline := Time.get_ticks_msec() + 30000
	while Time.get_ticks_msec() < deadline:
		if in_combat() and visible(FILL):
			return true
		await press(KEY_TAB)
		var target: Dictionary = client.target_state()
		if target.target == null or target.target_name != attacker:
			continue
		var gap: float = client.unit_transform(local_id).origin.distance_to(client.unit_transform(target.target).origin)
		if gap > MELEE_REACH:
			continue
		var known: Array = client.spells_state().known
		client.use_spell(PROVOKE if known.has(PROVOKE) else TIGER_PALM)
		for frame in range(180):
			await process_frame
			if in_combat() and visible(FILL):
				return true
	fail("No positive Stagger from %s" % attacker)
	return false
