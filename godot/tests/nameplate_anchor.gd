extends SceneTree

# Model-top anchor transforms, visibility during late model loading, and no fixed-height fallback.
# VERIFIED: Values below are CreatureDisplayInfo/CreatureModelData rows from
# data/db2/active (12.1.5.70448):
# display 328 (small), 1967 (medium), and 367 (Overloaded Harvest Golem, the live repro).
const ANCHOR_META := "nameplate_anchor"
const DISPLAY_META := "creature_display_id"
const CASES := [
	{"display_id": 328, "top_z": 0.582300067, "scale": 1.0, "origin": Vector3(2, 4, -1), "label": "small display 328"},
	{"display_id": 1967, "top_z": 2.96294427, "scale": 0.8, "origin": Vector3(-3, 6, 2), "label": "medium display 1967"},
	{"display_id": 367, "top_z": 3.62660313, "scale": 0.85, "origin": Vector3(5, 8, 4), "label": "large display 367"},
]

var failed := false

func _initialize() -> void:
	call_deferred("run_test")

func run_test() -> void:
	var world := Node3D.new()
	root.add_child(world)

	var late_unit := Node3D.new()
	late_unit.position = Vector3(10, 4, 5)
	world.add_child(late_unit)
	await process_frame
	expect_nil_anchor(late_unit, "before the replicated unit's model loads")

	var late_visual := Node3D.new()
	late_visual.name = "NpcVisualRoot"
	late_visual.set_meta(DISPLAY_META, 367)
	late_visual.scale = Vector3.ONE * 0.85
	late_unit.add_child(late_visual)
	await process_frame
	expect_nil_anchor(late_unit, "model loaded before its pick shape")

	late_visual.add_child(pick_area())
	await process_frame
	var missing_anchor: Variant = NameplateProbe.unit_anchor(late_unit)
	if typeof(missing_anchor) != TYPE_STRING or not str(missing_anchor).contains("367"):
		fail("loaded display without an anchor must report display ID 367, got %s" % str(missing_anchor))

	late_visual.set_meta(ANCHOR_META, Vector3(0, 3.62660313, 0))
	expect_anchor(
		late_unit,
		late_unit.global_position + Vector3(0, 3.62660313 * 0.85, 0),
		"late-loaded display 367",
	)

	for case in CASES:
		var unit := Node3D.new()
		unit.position = case.origin
		world.add_child(unit)
		var visual := Node3D.new()
		visual.name = "NpcVisualRoot"
		visual.set_meta(DISPLAY_META, case.display_id)
		visual.set_meta(ANCHOR_META, Vector3(0, case.top_z, 0))
		visual.scale = Vector3.ONE * case.scale
		unit.add_child(visual)
		visual.add_child(pick_area())
		await process_frame
		expect_anchor(
			unit,
			case.origin + Vector3(0, case.top_z * case.scale, 0),
			case.label,
		)

	var player := Node3D.new()
	player.position = Vector3(-2, 3, 7)
	world.add_child(player)
	var player_model := Node3D.new()
	player_model.name = "PlayerModel"
	player_model.set_meta(ANCHOR_META, Vector3(0, 1.74, 0))
	player.add_child(player_model)
	player_model.add_child(pick_area())
	await process_frame
	expect_anchor(player, player.position + Vector3(0, 1.74, 0), "player M2 attachment")

	if failed:
		quit(1)
		return
	print("FIXTURE NAMEPLATE_MODEL_ANCHOR_DONE small=328 medium=1967 large=367 late_load=true")
	quit(0)

func pick_area() -> Area3D:
	var area := Area3D.new()
	area.name = "UnitPick"
	var shape := CollisionShape3D.new()
	var box := BoxShape3D.new()
	box.size = Vector3.ONE
	shape.shape = box
	area.add_child(shape)
	return area

func expect_nil_anchor(unit: Node3D, label: String) -> void:
	var actual: Variant = NameplateProbe.unit_anchor(unit)
	if typeof(actual) != TYPE_NIL:
		fail("%s: expected no anchor while loading, got %s" % [label, str(actual)])

func expect_anchor(unit: Node3D, expected: Vector3, label: String) -> void:
	var actual: Variant = NameplateProbe.unit_anchor(unit)
	if typeof(actual) != TYPE_VECTOR3:
		fail("%s: expected a world anchor, got %s" % [label, str(actual)])
		return
	var point: Vector3 = actual
	if not point.is_equal_approx(expected):
		fail("%s: got %s, expected %s" % [label, str(point), str(expected)])

func fail(message: String) -> void:
	push_error(message)
	failed = true
