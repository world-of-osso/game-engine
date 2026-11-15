extends "res://tests/_fps_reprofile_frame_benchmark.gd"
## DIAGNOSTIC (uncommitted): Ruby Life Pools follower combat scene.
## The script queues Ruby through the Group Finder controls (clicks, like the 2026-10-13 run).
## Once inside, this script writes DIAG_MARKER `inside`; the driver stages the party out of
## the pack's reach (STAGE), this script measures `ooc`, writes `pull`; the driver stages
## the party onto the pack, this script measures `combat` while the player is in combat.
## Env: BENCH_* as frame_benchmark.gd, DIAG_MARKER, COMBAT_STAGE="x y z" (WoW),
## COMBAT_SEGMENT_S (default 15), COMBAT_SHOTS=<dir>, COMBAT_YAWS (comma list, probe only),
## COMBAT_SPELLS (comma list cast at the target to pull and, every COMBAT_CAST_S, during combat).

const RUBY_ENTRANCE := Vector3(1386.2, 131.0, 169.7)

func run_test() -> void:
	root.size = parse_resolution(OS.get_environment("BENCH_RESOLUTION"))
	var segment_s := float(OS.get_environment("COMBAT_SEGMENT_S")) if OS.get_environment("COMBAT_SEGMENT_S") != "" else 15.0
	var yaw := float(OS.get_environment("BENCH_CAMERA_YAW")) if OS.get_environment("BENCH_CAMERA_YAW") != "" else 0.0
	var character := OS.get_environment("BENCH_CHARACTER")
	RenderingServer.viewport_set_measure_render_time(root.get_viewport_rid(), true)
	client = load("res://scenes/client.tscn").instantiate()
	root.add_child(client)
	var error = client.connect_account(OS.get_environment("GODOT_TEST_SERVER"), OS.get_environment("BENCH_ACCOUNT"), PASSWORD, false)
	if error != "":
		fail("Fixture connection: " + error)
		return
	if not await enter_world(character):
		return
	if not await queue_ruby():
		return
	if not await wait_until(func(): return world_position().distance_to(RUBY_ENTRANCE) < 40.0 and Readiness.is_ready(client.account_state()), 300.0):
		fail("Not inside Ruby Life Pools: %s %s" % [world_position(), client.account_state().get("terrain", {})])
		return
	print("COMBAT_INSIDE position=", world_position())
	var close := client.find_child("PVEFrameCloseButton", true, false) as Control
	if close != null and close.is_visible_in_tree():
		await click(close)
	print("COMBAT_PANEL_OPEN ", close != null and close.is_visible_in_tree())
	player = client.get_node_or_null("WorldUnits/" + character) as Node3D
	await create_timer(3.0).timeout
	print("COMBAT_CAMERA entrance ", camera_report())
	client.set_world_minutes(WORLD_MINUTES)
	signal_driver("inside")
	var stage_parts := OS.get_environment("COMBAT_STAGE").split(" ")
	var stage := Vector3(float(stage_parts[0]), float(stage_parts[2]), -float(stage_parts[1]))
	if not await wait_until(func(): return world_position().distance_to(stage) < 8.0, 120.0):
		fail("Party was not staged at %s: %s" % [stage, world_position()])
		return
	player = client.get_node_or_null("WorldUnits/" + character) as Node3D
	client.set_camera_orbit(yaw, PITCH, DISTANCE)
	await create_timer(8.0).timeout
	# Ruby keeps some work pending (missing follower texture receipts); measure anyway and say so.
	await wait_until(func(): return Readiness.is_ready(client.account_state()), 30.0)
	print("COMBAT_PENDING ", pending_report())
	print("COMBAT_CAMERA stage ", camera_report())
	var yaws := OS.get_environment("COMBAT_YAWS")
	if yaws != "":
		for value in yaws.split(","):
			client.set_camera_orbit(float(value), PITCH, DISTANCE)
			await create_timer(1.0).timeout
			await shoot("yaw-%s" % value)
		client.set_camera_orbit(yaw, PITCH, DISTANCE)
	await measure_scene("ooc", segment_s)
	if OS.get_environment("COMBAT_ONLY_OOC") == "1":
		print("FIXTURE RUBY_OOC_DONE")
		client.free()
		quit(0)
		return
	if not await pull():
		fail("The pull did not start combat: " + str(world_position()))
		return
	client.set_camera_orbit(yaw, PITCH, DISTANCE)
	await create_timer(1.0).timeout
	print("COMBAT_CAMERA pull ", camera_report())
	await measure_scene("combat", segment_s)
	print("FIXTURE COMBAT_DONE")
	client.free()
	quit(0)

## One systems segment plus the combat share per frame; units, nameplates and particles are
## counted once before measuring, since a whole-tree search would land in measured frames.
func measure_scene(segment: String, seconds: float) -> void:
	var samples := {"frames": 0, "in_combat": 0}
	var counts := scene_counts()
	await begin(segment, true)
	var started := Time.get_ticks_msec()
	var shot := false
	var cast_s := float(OS.get_environment("COMBAT_CAST_S")) if OS.get_environment("COMBAT_CAST_S") != "" else 0.0
	var next_cast := 0
	while Time.get_ticks_msec() - started < seconds * 1000.0:
		samples.frames += 1
		samples.in_combat += int(in_combat())
		if segment == "combat" and cast_s > 0.0 and Time.get_ticks_msec() >= next_cast:
			next_cast = Time.get_ticks_msec() + int(cast_s * 1000.0)
			if client.target_state().get("health_text", "").begins_with("0 /") or client.target_state().get("target") == null:
				push_key(KEY_TAB, true)
				push_key(KEY_TAB, false)
			for spell in combat_spells():
				client.use_spell(spell)
		if not shot and Time.get_ticks_msec() - started > seconds * 500.0:
			shot = true
			recording = false
			await shoot(segment)
			last_usec = 0
			recording = true
		await process_frame
	await finish(segment, {"pending": pending_report(), "in_combat_share": float(samples.in_combat) / samples.frames,
		"units_mean": float(counts.units), "nameplates_mean": float(counts.nameplates),
		"particles_mean": float(counts.particles), "position": str(world_position())})

const QUEUE_CLICKS := ["MinimapLauncherButton", "LauncherEntryLFDMicroButton", "LFDQueueFrameTypeDropdown", "LFDQueueFrameTypeFollower",
	"LFDQueueFrameRoleButtonDPS", "LFDQueueFrameFollowerDungeon2436", "LFDQueueFrameFindGroupButton"]

func queue_ruby() -> bool:
	for name in QUEUE_CLICKS:
		var control: Control = null
		var deadline := Time.get_ticks_msec() + 60000
		while Time.get_ticks_msec() < deadline:
			control = client.find_child(name, true, false) as Control
			if control != null and control.is_visible_in_tree():
				break
			await create_timer(0.25).timeout
		if control == null or not control.is_visible_in_tree():
			fail("Group Finder control %s not visible" % name)
			return false
		await click(control)
		for frame in 6:
			await process_frame
		print("COMBAT_CLICK ", name)
	return true

## Tab-target the nearest enemy and cast at it until the player fights.
func pull() -> bool:
	print("COMBAT_SIGNAL pull")
	for attempt in 30:
		for down in [true, false]:
			var event := InputEventKey.new()
			event.keycode = KEY_TAB
			event.physical_keycode = KEY_TAB
			event.pressed = down
			root.push_input(event, true)
			await process_frame
		await process_frame
		for spell in combat_spells():
			var error: String = client.use_spell(spell)
			if error != "":
				print("COMBAT_PULL spell=%d error=%s" % [spell, error])
		var spells: Dictionary = client.spells_state()
		print("COMBAT_PULL attempt=%d target=%s cast_success=%s failures=%s" % [attempt, client.target_state(),
			spells.get("cast_success", []).size(), str(spells.get("cast_failures", spells.get("errors", ""))).left(300)])
		if await wait_until(func(): return in_combat(), 1.5):
			print("COMBAT_PULL target=", client.target_state())
			return true
	return false

## Warrior default: Charge, Heroic Throw, Auto Attack, whichever the target's range admits.
func combat_spells() -> Array:
	var listed := OS.get_environment("COMBAT_SPELLS")
	return Array(listed.split(",")).map(func(id): return int(id)) if listed != "" else [100, 57755, 6603]

func scene_counts() -> Dictionary:
	var units := client.get_node_or_null("WorldUnits")
	var nameplates := 0
	var particles := 0
	for node in root.find_children("*", "GPUParticles3D", true, false):
		particles += int((node as GPUParticles3D).emitting and (node as Node3D).is_visible_in_tree())
	for node in client.find_children("*Nameplate*", "", true, false):
		nameplates += int(node is CanvasItem and (node as CanvasItem).is_visible_in_tree())
	return {"units": units.get_child_count() if units != null else 0, "nameplates": nameplates, "particles": particles}

func shoot(label: String) -> void:
	var dir := OS.get_environment("COMBAT_SHOTS")
	if dir == "":
		return
	await RenderingServer.frame_post_draw
	root.get_texture().get_image().save_jpg("%s/%s.jpg" % [dir, label], 0.85)

func pending_report() -> String:
	var state: Dictionary = client.account_state()
	return "terrain=%s objects=%s unit_visuals=%s game_object_visuals=%s" % [state.terrain.pending_count,
		state.world_objects.pending, state.unit_visuals_pending, state.game_object_visuals_pending]

func camera_report() -> String:
	var camera := root.get_camera_3d()
	if camera == null or player == null:
		return "none"
	var offset := camera.global_position - player.global_position
	var feet := player.global_position
	return "distance=%.1f height=%.1f camera=%s player=%s terrain_at_player=%s terrain_at_camera=%s" % [offset.length(), offset.y,
		camera.global_position, feet, client.terrain_height_at(feet.x, feet.z), client.terrain_height_at(camera.global_position.x, camera.global_position.z)]

func in_combat() -> bool:
	return bool(client.assisted_combat_state().get("in_combat", false))

func world_position() -> Vector3:
	var position = client.account_state().local_player_position
	return position if position != null else Vector3.INF

func signal_driver(stage: String) -> void:
	print("COMBAT_SIGNAL ", stage)
	var file := FileAccess.open(OS.get_environment("DIAG_MARKER"), FileAccess.WRITE)
	file.store_line(stage)
	file.close()

func wait_until(condition: Callable, seconds: float) -> bool:
	var deadline := Time.get_ticks_msec() + int(seconds * 1000.0)
	while Time.get_ticks_msec() < deadline:
		if condition.call():
			return true
		await create_timer(0.25).timeout
	return false
