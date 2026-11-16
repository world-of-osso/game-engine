extends SceneTree
# Character-select game mode drawer (docs/specs/game-mode-select.md) through the
# production projection: Forever character select at 1920x1080, no account or server.
# GAME_MODE_CAPTURE_PATH: output directory for crops, 3x crops and comparisons.
# GAME_MODE_RETAIL_LOGOS: directory with 7242277.blp (Midnight expansion logo) and
# 5661115.blp (Plunderstorm logo), extracted privately; it adds the Retail reference.

const CASES := 10
const MARGIN := 40
const PULSE_PEAK := 0.8
const OUTLINE := Color(1.0, 0.0, 1.0)
const STANDARD := "GameModeButton_8"
const SURVIVAL := "GameModeButton_100001"

var completion = preload("res://tests/completion.gd").new(self, CASES)
var output: String

func _initialize() -> void:
	call_deferred("run")

func run() -> void:
	root.content_scale_size = Vector2i.ZERO
	root.size = Vector2i(1920, 1080)
	# The headless cage has no pointer device: without this the window never sees the
	# mouse and Godot updates no hover.
	root.notification(Node.NOTIFICATION_WM_MOUSE_ENTER)
	output = OS.get_environment("GAME_MODE_CAPTURE_PATH")
	if not completion.require(not output.is_empty(), "Set GAME_MODE_CAPTURE_PATH"):
		return
	completion.finish(await run_cases())

func run_cases() -> bool:
	var retail := OS.get_environment("GAME_MODE_RETAIL_LOGOS")
	for case in ["closed", "open", "hover", "disabled", "selected", "error", "none"]:
		if not completion.step(await drawer_case(case), case):
			return false
	if not completion.step(await retail_case(retail), "retail"):
		return false
	if not completion.step(await survival_create_case(), "survival create"):
		return false
	return completion.step(await survival_race_name_case(), "survival race name")

func settle() -> bool:
	for frame in range(12):
		await process_frame
		await RenderingServer.frame_post_draw
	return true

## Pointer motion; the offline canvas applies hover input when its actions are read.
func move(ui: Node, point: Vector2) -> bool:
	var event := InputEventMouseMotion.new()
	event.position = point
	event.global_position = point
	Input.parse_input_event(event)
	await process_frame
	await process_frame
	if not completion.require(ui.pop_action() == "", "motion makes no action"):
		return false
	var hovered := root.gui_get_hovered_control()
	print("HOVERED: ", point, " ", hovered.get_path() if hovered else "none")
	return await settle()

func node(ui: Node, name: String) -> Control:
	return ui.find_child(name, true, false) as Control

func shown(ui: Node, name: String) -> bool:
	var control := node(ui, name)
	return control != null and control.is_visible_in_tree()

func open_preview(case: String) -> Node:
	var ui = ClassDB.instantiate("RegistryUi")
	root.add_child(ui)
	if not completion.require(ui.show_game_mode_preview(case) == "", "preview " + case):
		return null
	ui.pin_game_mode_pulse(PULSE_PEAK)
	return ui

## Nav tray and the drawer area below it, the same region in every drawer case.
func crop_rect(ui: Node) -> Rect2i:
	var tabs := node(ui, "CharSelectTopNavTabs").get_global_rect()
	var mode := node(ui, "CharSelectModeTab").get_global_rect()
	var drawer := node(ui, "GameModeDrawer").get_global_rect()
	var area := tabs.merge(Rect2(Vector2(mode.get_center().x - 232, drawer.position.y), Vector2(464, 122 + 30)))
	return Rect2i(area.grow(MARGIN)).intersection(Rect2i(Vector2i.ZERO, root.size))

func save(image: Image, label: String) -> bool:
	if not completion.require(image.save_png(output.path_join(label + ".png")) == OK, "save " + label):
		return false
	var big := image.duplicate() as Image
	big.resize(image.get_width() * 3, image.get_height() * 3, Image.INTERPOLATE_NEAREST)
	if not completion.require(big.save_png(output.path_join(label + "-3x.png")) == OK, "save 3x " + label):
		return false
	print("CAPTURE: ", label, " ", image.get_size())
	return true

func grab(region: Rect2i) -> Image:
	return root.get_texture().get_image().get_region(region)

## Retail geometry computed here from GameModeSelect.xml and the nav anchor, not read
## from the client: drawer TOP 20 below the button, 244x122 buttons overlapping 24,
## background inset 10, SelectionArrow 50x50 centred 6 above the selected button.
func retail_rects(ui: Node, count: int, selected: int) -> Array[Rect2]:
	var mode := node(ui, "CharSelectModeTab").get_global_rect()
	var width := count * 244 - (count - 1) * 24
	var drawer := Rect2(mode.get_center().x - width / 2.0, mode.end.y + 20, width, 122)
	var rects: Array[Rect2] = [drawer, Rect2(drawer.position + Vector2(10, 0), Vector2(width - 20, 122))]
	for index in range(count):
		rects.append(Rect2(drawer.position + Vector2(index * 220, 0), Vector2(244, 122)))
	var arrow_centre := drawer.position + Vector2(selected * 220 + 122, -6)
	rects.append(Rect2(arrow_centre - Vector2(25, 25), Vector2(50, 50)))
	return rects

func outlined(image: Image, region: Rect2i, rects: Array[Rect2]) -> Image:
	var copy := image.duplicate() as Image
	for rect in rects:
		var r := Rect2i(rect).intersection(region)
		r.position -= region.position
		for x in range(r.position.x, r.end.x):
			copy.set_pixel(x, r.position.y, OUTLINE)
			copy.set_pixel(x, r.end.y - 1, OUTLINE)
		for y in range(r.position.y, r.end.y):
			copy.set_pixel(r.position.x, y, OUTLINE)
			copy.set_pixel(r.end.x - 1, y, OUTLINE)
	return copy

func side_by_side(left_crop: Image, right_crop: Image) -> Image:
	var gap := 12
	var left := left_crop.duplicate() as Image
	var right := right_crop.duplicate() as Image
	left.convert(Image.FORMAT_RGBA8)
	right.convert(Image.FORMAT_RGBA8)
	var image := Image.create(left.get_width() + gap + right.get_width(), maxi(left.get_height(), right.get_height()), false, Image.FORMAT_RGBA8)
	image.fill(Color(0.1, 0.1, 0.1))
	image.blit_rect(left, Rect2i(Vector2i.ZERO, left.get_size()), Vector2i.ZERO)
	image.blit_rect(right, Rect2i(Vector2i.ZERO, right.get_size()), Vector2i(left.get_width() + gap, 0))
	return image

func check_drawer_geometry(ui: Node, count: int) -> bool:
	var mode := node(ui, "CharSelectModeTab").get_global_rect()
	var drawer := node(ui, "GameModeDrawer").get_global_rect()
	var width := count * 244 - (count - 1) * 24
	print("GEOMETRY: mode=", mode, " drawer=", drawer)
	if not completion.require(absf(drawer.get_center().x - mode.get_center().x) <= 0.5, "drawer centred under MODE"):
		return false
	if not completion.require(absf(drawer.position.y - (mode.end.y + 20)) <= 0.5, "drawer 20 below MODE"):
		return false
	if not completion.require(drawer.size == Vector2(width, 122), "drawer %s" % drawer.size):
		return false
	# Retail CharSelectCharacterName sits on Enter World, clear of the drawer.
	var name_rect := node(ui, "CharSelectCharacterName").get_global_rect()
	var enter := node(ui, "EnterWorld").get_global_rect()
	print("GEOMETRY: name=", name_rect, " enter=", enter)
	if not completion.require(absf(name_rect.end.y - (enter.position.y - 3)) <= 0.5, "name 3 above Enter World"):
		return false
	return completion.require(not name_rect.intersects(drawer), "drawer clear of the character name")

var standard_crop: Image

func drawer_case(case: String) -> bool:
	var ui := open_preview("open" if case == "hover" else case)
	if ui == null or not completion.step(await settle(), "settle"):
		return false
	var region := crop_rect(ui)
	var ok := true
	match case:
		"closed":
			ok = completion.require(not shown(ui, "GameModeDrawer"), "closed drawer") \
				and completion.require(shown(ui, "CharSelectModeTabArrow"), "closed arrow") \
				and completion.require(not shown(ui, "CharSelectModeTabTutorialBadge"), "acknowledged badge")
		"open":
			ok = check_drawer_geometry(ui, 2) \
				and completion.require(node(ui, STANDARD).modulate.a == 1.0, "selected alpha") \
				and completion.require(node(ui, SURVIVAL).modulate.a == 0.5, "unselected alpha") \
				and completion.require(shown(ui, STANDARD + "Arrow") and not shown(ui, SURVIVAL + "Arrow"), "selection arrow") \
				and completion.require(shown(ui, SURVIVAL + "Pulse"), "promo pulse") \
				and completion.require(not shown(ui, "CharSelectModeTabArrow"), "open drops arrow") \
				and completion.require(shown(ui, "CharSelectModeTabTutorialBadge"), "tutorial badge")
		"hover":
			ok = await move(ui, node(ui, SURVIVAL).get_global_rect().get_center() + Vector2(40, 0)) \
				and completion.require(node(ui, SURVIVAL).modulate.a == 1.0, "hover alpha") \
				and completion.require(not shown(ui, SURVIVAL + "Pulse"), "hover stops pulse")
		"disabled":
			ok = await move(ui, node(ui, SURVIVAL).get_global_rect().get_center() + Vector2(40, 0)) \
				and completion.require(node(ui, SURVIVAL).modulate.a == 0.5, "disabled stays dim") \
				and await show_tooltip(ui)
		"none":
			ok = completion.require(shown(ui, "GameModeNoModesText"), "no-modes text") \
				and check_drawer_geometry_none(ui)
		"error":
			ok = completion.require(shown(ui, "GameModeError"), "error text")
	if not ok:
		return false
	var image := grab(region)
	if case == "disabled":
		var tooltip := find_tooltip()
		if not completion.require(tooltip.has_area(), "disabled tooltip shown"):
			return false
		if tooltip.has_area():
			region = region.merge(Rect2i(tooltip.grow(8))).intersection(Rect2i(Vector2i.ZERO, root.size))
			image = grab(region)
	var label: String = {"closed": "closed", "open": "open-standard", "hover": "survival-hover", "disabled": "disabled-hover-tooltip", "selected": "survival-selected", "error": "switch-error", "none": "no-game-modes"}[case]
	if not save(image, label):
		return false
	if case == "open":
		standard_crop = image
		if not save(outlined(image, region, retail_rects(ui, 2, 0)), label + "-retail-rects"):
			return false
	await free_all()
	return completion.case_done()

func check_drawer_geometry_none(ui: Node) -> bool:
	var drawer := node(ui, "GameModeDrawer").get_global_rect()
	return completion.require(drawer.size == Vector2(270, 122), "no-modes drawer %s" % drawer.size)

var tooltip_ui: Node

func show_tooltip(owner: Node) -> bool:
	tooltip_ui = ClassDB.instantiate("RegistryUi")
	root.add_child(tooltip_ui)
	var error: String = tooltip_ui.show_frame_tooltip_preview(owner, SURVIVAL, Vector2(root.size))
	if not completion.require(error == "", "tooltip " + error):
		return false
	return await settle()

func find_tooltip() -> Rect2:
	if tooltip_ui == null:
		return Rect2()
	var frame := node(tooltip_ui, "TooltipFrame")
	if frame == null:
		return Rect2()
	print("TOOLTIP: ", frame.get_global_rect())
	return frame.get_global_rect()

func free_all() -> void:
	for child in root.get_children():
		if child.get_class() == "RegistryUi":
			child.queue_free()
	tooltip_ui = null
	await process_frame
	await process_frame

func retail_case(logos: String) -> bool:
	if logos.is_empty():
		print("SKIP: retail reference (GAME_MODE_RETAIL_LOGOS unset)")
		return completion.case_done()
	# UI files outside data/ load through res:// paths; the checkout is the project's parent.
	var checkout := ProjectSettings.globalize_path("res://").get_base_dir().get_base_dir()
	if not completion.require(logos.begins_with(checkout + "/"), "GAME_MODE_RETAIL_LOGOS inside the checkout"):
		return false
	var logo_dir := "res://.." + logos.trim_prefix(checkout)
	var ui = ClassDB.instantiate("RegistryUi")
	root.add_child(ui)
	var error: String = ui.show_game_mode_retail_reference(logo_dir.path_join("7242277.blp"), logo_dir.path_join("5661115.blp"))
	if not completion.require(error == "", "retail reference " + error):
		return false
	ui.pin_game_mode_pulse(PULSE_PEAK)
	if not completion.step(await settle(), "settle") or not check_drawer_geometry(ui, 2):
		return false
	var region := crop_rect(ui)
	var image := grab(region)
	if not save(image, "retail-reference-open"):
		return false
	if not save(outlined(image, region, retail_rects(ui, 2, 0)), "retail-reference-open-retail-rects"):
		return false
	if standard_crop != null and not save(side_by_side(standard_crop, image), "compare-open-ours-vs-retail"):
		return false
	await free_all()
	return completion.case_done()

func survival_create_case() -> bool:
	for background in [-1, 0]:
		var ui = ClassDB.instantiate("RegistryUi")
		root.add_child(ui)
		if not completion.require(ui.show_survival_create_preview(1, background) == "", "survival create"):
			return false
		if not completion.step(await settle(), "settle"):
			return false
		var picker := node(ui, "SurvivalBackgroundPicker")
		var next := node(ui, "CharCreateNext") as BaseButton
		if not completion.require(picker != null and picker.is_visible_in_tree(), "background picker"):
			return false
		if not completion.require(node(ui, "ClassGrid") == null, "class grid replaced"):
			return false
		if not completion.require(next.disabled == (background < 0), "Customize needs a background"):
			return false
		var region := Rect2i(picker.get_global_rect().merge(next.get_global_rect()).grow(MARGIN)).intersection(Rect2i(Vector2i.ZERO, root.size))
		if not save(grab(region), "survival-create-%s" % ("none" if background < 0 else "medic")):
			return false
		await free_all()
	return completion.case_done()

# Survival race names (user decision 2026-11-15): a Blood Elf selected in survival
# creation is labelled "Sunborn".
func survival_race_name_case() -> bool:
	var ui = ClassDB.instantiate("RegistryUi")
	root.add_child(ui)
	if not completion.require(ui.show_survival_create_preview(10, 5) == "", "survival Sunborn"):
		return false
	if not completion.step(await settle(), "settle"):
		return false
	var label := ui.find_child("Race_10_Label", true, false) as Label
	if not completion.require(label != null and label.is_visible_in_tree(), "Race_10_Label shown"):
		return false
	if not completion.require(label.text == "Sunborn", "Race_10_Label %s" % label.text):
		return false
	var button := node(ui, "Race_10")
	var region := Rect2i(button.get_global_rect().merge(label.get_global_rect()).grow(MARGIN)).intersection(Rect2i(Vector2i.ZERO, root.size))
	if not save(grab(region), "survival-create-sunborn"):
		return false
	await free_all()
	return completion.case_done()
