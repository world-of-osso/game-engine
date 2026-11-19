extends "res://tests/survival_spellbook_live.gd"

# Run once with PAPERDOLL_MODE=survival and once with PAPERDOLL_MODE=standard.
# The private account must have a level-one Militia and a standard Warrior.
const SHEET := "CharacterFrameUI"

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
	await tap(KEY_C)
	if not await until(func(): return client.character_frame_state().model_shown, "local character model", 30000):
		return
	if not await check_sheet(survival):
		return
	var frame := shown_control(SHEET, "CharacterFrame")
	if not await save_crop(frame.get_global_rect(), "character-frame-%s-3x.png" % mode):
		return
	print("PASS: Forever ", mode, " Character frame renders its character and stays above the overlapping damage meter")
	client.free()
	quit(0)

func check_sheet(survival: bool) -> bool:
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
	await hover_point(Vector2(1550, 45))
	await RenderingServer.frame_post_draw
	var model := shown_control(SHEET, "CharacterModelView") as TextureRect
	if model == null or model.texture.get_image().get_used_rect().size.y < 100:
		fail("The model viewport did not render the character")
		return false
	var job := shown_control(SHEET, "CharacterLevelTextClass") as Label
	var expected := "Militia" if survival else "Warrior"
	if job == null or job.text != expected:
		fail("Character frame level line did not show " + expected)
		return false
	if survival and not await until(func(): return stat_value("Stamina:") == "103", "Militia maximum stamina"):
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
