extends "res://tests/survival_spellbook_live.gd"

# Run once with PAPERDOLL_MODE=survival and once with PAPERDOLL_MODE=standard.
# The private account must have a level-one Militia and a standard Warrior.
const SHEET := "CharacterFrameUI"
const UNITS := "UnitFramesUI"

func run_test() -> void:
	var mode := OS.get_environment("PAPERDOLL_MODE")
	if mode not in ["survival", "standard"]:
		fail("Set PAPERDOLL_MODE to survival or standard")
		return
	var survival := mode == "survival"
	if not await connect_fixture() or not await enter_mode(survival):
		return
	if not await until(func(): return shown_control("DamageMeterUI", "DamageMeterFlareSkin") != null, "Forever damage meter", 30000):
		return
	var stamina := ""
	if survival:
		if not await prepare_living_survivor():
			return
		stamina = stamina_max()
	if not await open_sheet() or not await check_composited_body("first open"):
		return
	await tap(KEY_C)
	if not await until(func(): return not client.character_frame_state().open, "closed Character frame"):
		return
	if not await open_sheet() or not await check_composited_body("reopen"):
		return
	if not await check_sheet(survival, stamina):
		return
	var frame := shown_control(SHEET, "CharacterFrame")
	if not await save_crop(frame.get_global_rect(), "character-frame-%s-3x.png" % mode):
		return
	print("PASS: Forever ", mode, " Character frame renders its body on first open and reopen above the overlapping damage meter")
	client.free()
	quit(0)

func prepare_living_survivor() -> bool:
	if not await until(func(): return release_button() != null or not stamina_max().is_empty(), "living survivor or Death prompt", 30000):
		return false
	var release := release_button()
	if release:
		await click_control(release, MOUSE_BUTTON_LEFT)
	return await until(func(): return stamina_max() == "103" and release_button() == null, "living level-one Militia with 103 maximum stamina", 30000)

func release_button() -> Control:
	for label in client.find_children("StaticPopup*Text", "Label", true, false):
		if label.is_visible_in_tree() and "Release to the nearest graveyard?" in label.text:
			return client.find_child(str(label.name).trim_suffix("Text") + "Button1", true, false) as Control
	return null

func stamina_max() -> String:
	var text := shown_control(UNITS, "PlayerManaBarText") as Label
	var values := text.text.split(" / ") if text else PackedStringArray()
	return values[1] if values.size() == 2 else ""

func open_sheet() -> bool:
	await tap(KEY_C)
	return await until(func(): return client.character_frame_state().model_shown, "local character model", 30000)

func check_composited_body(phase: String) -> bool:
	await hover_point(Vector2(1550, 45))
	var model := shown_control(SHEET, "CharacterModelView") as TextureRect
	if not model or not model.texture:
		fail("Missing Character model view: " + phase)
		return false
	var bounds := Rect2i(model.get_global_rect())
	var shown := await drawn_region(bounds)
	model.hide()
	var hidden := await drawn_region(bounds)
	model.show()
	await drawn_region(bounds)
	# A valid offscreen render is not sufficient: the backdrop can cover the entire view.
	var changed := 0
	for y in range(0, bounds.size.y, 4):
		for x in range(0, bounds.size.x, 4):
			if shown.get_pixel(x, y) != hidden.get_pixel(x, y):
				changed += 1
	if changed < 500:
		fail("No drawn body in the Character frame on %s: %d changed samples" % [phase, changed])
		return false
	print("PAPERDOLL painted body: ", phase, " ", changed, " changed samples")
	return true

func drawn_region(bounds: Rect2i) -> Image:
	for i in range(4):
		await process_frame
		await RenderingServer.frame_post_draw
	return root.get_texture().get_image().get_region(bounds)

func check_sheet(survival: bool, stamina: String) -> bool:
	var frame := shown_control(SHEET, "CharacterFrame")
	var meter := shown_control("DamageMeterUI", "DamageMeterFlareSkin")
	if not frame or not meter or not frame.get_global_rect().intersects(meter.get_global_rect()):
		fail("The damage meter and Character frame must overlap in the fixture")
		return false
	var sheet_canvas := client.get_node(SHEET) as CanvasLayer
	var hud_canvas := client.get_node("DamageMeterUI") as CanvasLayer
	if sheet_canvas.layer <= hud_canvas.layer:
		fail("The damage-meter border and backdrop draw above the Character frame")
		return false
	var job := shown_control(SHEET, "CharacterLevelTextClass") as Label
	var expected := "Militia" if survival else "Warrior"
	if job == null or job.text != expected:
		fail("Character frame level line did not show " + expected)
		return false
	if survival and stat_value("Stamina:") != stamina:
		fail("Character Stamina must equal the player frame maximum %s; got %s" % [stamina, stat_value("Stamina:")])
		return false
	return true

func stat_value(title: String) -> String:
	for index in range(1, 9):
		var stem := "CharacterStatsPaneStat%d" % index
		var label := shown_control(SHEET, stem + "Label") as Label
		if label and label.text == title:
			var value := shown_control(SHEET, stem + "Value") as Label
			return value.text if value else ""
	return ""
