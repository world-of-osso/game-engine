extends SceneTree

# Offline native projection proof using server-shaped stash and story snapshots.
# The same state transitions are exercised in the private-server deathloop fixture.
var output := OS.get_environment("MINIMAP_CORPSE_ARTIFACTS")
var prefix := OS.get_environment("MINIMAP_CORPSE_PHASE")
var verify := prefix == "after"
var failed := false

func _initialize() -> void:
	call_deferred("run")

func settle() -> void:
	for index in range(8):
		await process_frame
		await RenderingServer.frame_post_draw

func check(passed: bool, label: String) -> void:
	print("MINIMAP ", label, ": ", passed)
	if verify and not passed:
		failed = true

func run() -> void:
	root.content_scale_size = Vector2i.ZERO
	root.size = Vector2i(1920, 1080)
	var ui = ClassDB.instantiate("RegistryUi")
	root.add_child(ui)
	if not ui.show_forever_minimap_preview().is_empty():
		quit(1)
		return
	await settle()
	# Add the markers only after the player arrow's actual CanvasItem exists.
	for pose in [["coincident", 0.0, 0.0, 0.0, 0.0], ["near", 0.0, 74.0, 45.0, -60.0], ["north-edge", 1000.0, 0.0, -100.0, 0.0]]:
		if not ui.set_survival_minimap_preview(pose[1], pose[2], pose[3], pose[4]).is_empty():
			quit(1)
			return
		await settle()
		var arrow := ui.find_child("MinimapPlayerArrow", true, false) as Control
		var corpse := ui.find_child("MinimapCorpse1", true, false) as Control
		var poi := ui.find_child("MinimapStoryAreaPoi0", true, false) as Control
		var cluster := ui.find_child("MinimapCluster", true, false) as Control
		var band := ui.find_child("MinimapTitleBand", true, false) as Control
		if arrow == null or corpse == null or poi == null or cluster == null or band == null:
			quit(1)
			return
		var center := arrow.get_global_rect().get_center()
		var diameter := 466.66667
		var size := band.get_global_rect().size.x
		var corpse_rect := corpse.get_global_rect()
		var poi_rect := poi.get_global_rect()
		var expected_poi := center + Vector2(pose[4], -pose[3]) * size / diameter
		check(poi_rect.get_center().distance_to(expected_poi) < 1.0, pose[0] + " story marker at authored position")
		check(arrow.z_index > corpse.z_index and arrow.z_index > poi.z_index, pose[0] + " player arrow above late pins")
		if pose[0] == "north-edge":
			check(corpse_rect.position.y >= band.get_global_rect().end.y - 1.0 and abs(corpse_rect.get_center().x - center.x) < 1.0, "north edge below opaque band")
		else:
			var expected_corpse := center + Vector2(pose[2], -pose[1]) * size / diameter
			check(corpse_rect.get_center().distance_to(expected_corpse) < 1.0, pose[0] + " corpse at stash position")
		var image := root.get_texture().get_image().get_region(Rect2i(cluster.get_global_rect()))
		image.resize(image.get_width() * 3, image.get_height() * 3, Image.INTERPOLATE_NEAREST)
		if image.save_png(output.path_join(prefix + "-" + pose[0] + "-3x.png")) != OK:
			quit(1)
			return
	if verify and not failed:
		print("ALL_CASES_DONE 3/3")
	quit(1 if failed else 0)
