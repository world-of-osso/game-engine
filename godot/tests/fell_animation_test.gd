extends SceneTree

## Headless checks of world/fell_animation.gd: the landing angle on flat, falling and
## crown-propped ground, the eased rod curve, and one felling's phases on a fixed 1/30 s step.
## Run: godot --headless --path godot -s res://tests/fell_animation_test.gd

const FellAnimation := preload("res://world/fell_animation.gd")
const STEP := 1.0 / 30.0

var failures := 0

func _initialize() -> void:
	call_deferred("run")

func run() -> void:
	landing_angles()
	rod_curve()
	await felling_timeline()
	print("FELL_ANIMATION_TEST %s failures=%d" % ["PASS" if failures == 0 else "FAIL", failures])
	quit(1 if failures > 0 else 0)

func expect(ok: bool, what: String) -> void:
	if not ok:
		failures += 1
		push_error("FAIL " + what)

func trunk(height: float) -> PackedVector2Array:
	var points := PackedVector2Array()
	for y in range(1, int(height) + 1):
		points.append(Vector2(0.0, float(y)))
	return points

func ground(slope_degrees: float, spacing: float, count: int) -> PackedFloat32Array:
	var heights := PackedFloat32Array()
	for i in count:
		heights.append(-i * spacing * tan(deg_to_rad(slope_degrees)))
	return heights

func landing_angles() -> void:
	var flat := rad_to_deg(FellAnimation.landing_angle(trunk(12.0), ground(0.0, 0.5, 40), 0.5))
	expect(absf(flat - 90.0) <= 0.5, "bare trunk lands flat at 90 degrees, got %.2f" % flat)
	var downhill := rad_to_deg(FellAnimation.landing_angle(trunk(12.0), ground(20.0, 0.5, 40), 0.5))
	expect(absf(downhill - 110.0) <= 0.5, "bare trunk lands on a 20 degree fall at 110, got %.2f" % downhill)
	# A crown point 3 yd ahead of the trunk top touches the flat ground before the trunk does.
	var crowned := trunk(12.0)
	crowned.append(Vector2(3.0, 12.0))
	var propped := rad_to_deg(FellAnimation.landing_angle(crowned, ground(0.0, 0.5, 40), 0.5))
	expect(absf(propped - (90.0 - rad_to_deg(atan(3.0 / 12.0)))) <= 0.5,
		"crown props the trunk at %.2f, got %.2f" % [90.0 - rad_to_deg(atan(3.0 / 12.0)), propped])

func rod_curve() -> void:
	var curve := FellAnimation.rod_fall_curve(deg_to_rad(90.0))
	expect(curve[0] == 0.0 and curve[curve.size() - 1] == 1.0, "curve runs 0 to 1")
	var rising := true
	for i in range(1, curve.size()):
		rising = rising and curve[i] >= curve[i - 1]
	expect(rising, "curve never goes back")
	var half := curve[curve.size() / 2]
	expect(half < 0.25, "half the time covers under a quarter of the fall (ease-in), got %.3f" % half)

func tilt(node: Node3D) -> float:
	return rad_to_deg(node.global_transform.basis.y.normalized().angle_to(Vector3.UP))

func felling_timeline() -> void:
	var tree := Node3D.new()
	root.add_child(tree)
	tree.global_position = Vector3(5.0, 2.0, -3.0)
	var opacity := [1.0]
	var fell := FellAnimation.new()
	root.add_child(fell)
	fell.set_process(false)
	fell.setup(tree, tree.global_position, Vector3(1.0, 0.0, 0.0), deg_to_rad(80.0), Vector3.UP,
		func(value: float) -> void: opacity[0] = value)
	fell.chop()
	var shake := 0.0
	for frame in 15:
		fell.advance(STEP)
		shake = maxf(shake, tilt(tree))
	expect(shake > 0.5 and shake <= fell.shake_degrees + 0.01, "chop shakes up to %.2f degrees, got %.2f" % [fell.shake_degrees, shake])
	for frame in 60:
		fell.advance(STEP)
	expect(tilt(tree) < 0.05, "shake settles upright, got %.3f" % tilt(tree))
	var before := tilt(tree)
	fell.fell()
	fell.advance(STEP)
	expect(tilt(tree) - before < 0.5, "first fall step leaves upright without a jump, got %.3f" % tilt(tree))
	expect(tree.global_transform.basis.y.x > 0.0, "the crown falls toward +X")
	var steps := 1
	while fell.phase == FellAnimation.Phase.FALLING and steps < 200:
		fell.advance(STEP)
		steps += 1
	expect(absf(steps * STEP - fell.fall_seconds) <= STEP, "fall lasts %.1f s, took %.3f" % [fell.fall_seconds, steps * STEP])
	expect(absf(tilt(tree) - 80.0) <= 0.05, "lands at the landing angle, got %.2f" % tilt(tree))
	expect(absf(tree.global_position.distance_to(Vector3(5.0, 2.0, -3.0))) < 1e-4, "the base stays on the pivot")
	var lifted := 0.0
	while fell.phase != FellAnimation.Phase.FADING and steps < 400:
		fell.advance(STEP)
		lifted = maxf(lifted, 80.0 - tilt(tree))
		steps += 1
	expect(lifted > 0.5 and lifted <= fell.bounce_degrees, "bounce lifts up to %.1f degrees, got %.2f" % [fell.bounce_degrees, lifted])
	while fell.phase != FellAnimation.Phase.DONE and steps < 600:
		fell.advance(STEP)
		steps += 1
	expect(not tree.visible and opacity[0] == 0.0, "the fade ends hidden at opacity 0, got %.3f" % opacity[0])
	var expected := fell.fall_seconds + fell.rest_seconds + fell.fade_seconds
	expect(absf(steps * STEP - expected) <= 2.0 * STEP, "fall to gone takes %.1f s, took %.3f" % [expected, steps * STEP])
	await process_frame
