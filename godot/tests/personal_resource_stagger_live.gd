extends "res://tests/personal_resource_display_live.gd"

## Run against an owned server with a level-10+ Monk and a reachable hostile.
## Uses the base fixture's GODOT_TEST_SERVER, PRD_ACCOUNT, PRD_SHOTS and fbtest password.
## PRD_ATTACKER names the creature to taunt. Stage it within Provoke's 30 yd range.

const BREWMASTER := 268
const STAGGER := 115069
const STAGGER_NODE := "TalentNode109827Entry136086Spell115069Button"
const PROVOKE := 115546
const PROVOKE_RANGE := 30.0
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
	if not await enter_world():
		return
	local_id = client.account_state().local_player_id
	client.set_world_minutes(720.0)
	if not await select_brewmaster() or not await enable_option():
		return
	var empty := func(): return visible("PersonalResourceDisplayHealthBarFill") and visible(ALTERNATE) and not visible(FILL)
	if not await wait_until(empty, 5000, "live player and empty Stagger bar"):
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
	if stagger_selected():
		return true
	await press(KEY_N)
	if not await wait_until(func(): return control_visible("SpellBookUI", STAGGER_NODE), 10000, "Stagger talent node"):
		return false
	await click(control("SpellBookUI", STAGGER_NODE))
	await click(control("SpellBookUI", "TalentApply"))
	if not await wait_until(stagger_selected, 10000, "server-confirmed Stagger talent"):
		return false
	await press(KEY_N)
	return true

func stagger_selected() -> bool:
	var query: Dictionary = client.spell_priority_state(local_id, PackedInt32Array([STAGGER]))
	var state = JSON.parse_string(query.get("state_json", ""))
	if not state is Dictionary or not state.get("trait_config") is Dictionary:
		return false
	for entry: Dictionary in state.trait_config.entries:
		if entry.node_id == 109827 and entry.entry_id == 136086 and entry.rank > 0:
			return true
	return false

func take_stagger_damage() -> bool:
	var attacker := OS.get_environment("PRD_ATTACKER")
	if attacker == "":
		fail("PRD_ATTACKER is required")
		return false
	var seen := {}
	var deadline := Time.get_ticks_msec() + 45000
	while Time.get_ticks_msec() < deadline:
		if not visible("PersonalResourceDisplayHealthBarFill"):
			fail("Player died before a positive Stagger fill was observed")
			return false
		if in_combat() and visible(FILL):
			return true
		await press(KEY_TAB)
		var target: Dictionary = client.target_state()
		if target.target == null:
			continue
		seen[target.target_name] = true
		if target.target_name != attacker:
			continue
		var subject: Variant = client.unit_transform(target.target)
		if subject == null:
			continue
		var gap: float = client.unit_transform(local_id).origin.distance_to(subject.origin)
		if gap > PROVOKE_RANGE:
			continue
		var error: String = client.use_spell(PROVOKE)
		if error != "":
			fail(error)
			return false
		print("FIXTURE PROVOKE ", attacker, " gap=", gap)
		# Keep the selected attacker through its approach and the full Provoke cooldown.
		var swing_deadline := Time.get_ticks_msec() + 10000
		while Time.get_ticks_msec() < swing_deadline and visible("PersonalResourceDisplayHealthBarFill"):
			await process_frame
			if in_combat() and visible(FILL):
				return true
	fail("No positive Stagger from %s; seen=%s position=%s" % [attacker, seen.keys(), client.unit_transform(local_id).origin])
	return false
