extends SceneTree

## Headless checks of world/gather_node_animation.gd on a fixed 1/30 s step: chops jolt and
## settle, the split hands the node over to the yield, the yield despawns, the node regrows to
## its placed transform, and the phases take their configured times.
## Run: godot --headless --path godot -s res://tests/gather_node_animation_test.gd

const GatherNodeAnimation := preload("res://world/gather_node_animation.gd")
const STEP := 1.0 / 30.0

var failures := 0

func _initialize() -> void:
	call_deferred("run")

func expect(ok: bool, what: String) -> void:
	if not ok:
		failures += 1
		push_error("FAIL " + what)

func tilt(node: Node3D) -> float:
	return rad_to_deg(node.global_transform.basis.y.normalized().angle_to(Vector3.UP))

func run_until(gather: Node, phase: int, limit: int) -> int:
	var steps := 0
	while gather.phase != phase and steps < limit:
		gather.advance(STEP)
		steps += 1
	return steps

func run() -> void:
	var node := Node3D.new()
	var yield_node := Node3D.new()
	root.add_child(node)
	root.add_child(yield_node)
	node.global_position = Vector3(3.0, 1.0, -2.0)
	yield_node.global_position = Vector3(3.0, 1.0, -2.0)
	var placed := node.global_transform
	var node_opacity := [1.0]
	var yield_opacity := [1.0]
	var gather := GatherNodeAnimation.new()
	root.add_child(gather)
	gather.set_process(false)
	gather.setup(node, Vector3(3.0, 1.0, -2.0), Vector3(1.0, 0.0, 0.0),
		func(value: float) -> void: node_opacity[0] = value, yield_node,
		func(value: float) -> void: yield_opacity[0] = value)
	expect(not yield_node.visible and yield_opacity[0] == 0.0, "yield starts hidden")
	gather.chop()
	var jolt := 0.0
	for frame in 10:
		gather.advance(STEP)
		jolt = maxf(jolt, tilt(node))
	expect(jolt > 0.3 and jolt <= gather.shake_degrees + 0.01, "chop jolts up to %.1f degrees, got %.2f" % [gather.shake_degrees, jolt])
	for frame in 40:
		gather.advance(STEP)
	expect(tilt(node) < 0.02, "jolt settles, got %.3f" % tilt(node))
	gather.split()
	expect(yield_node.visible, "split shows the yield")
	var steps := run_until(gather, GatherNodeAnimation.Phase.YIELD, 100)
	expect(absf(steps * STEP - gather.split_seconds) <= STEP, "split lasts %.1f s, took %.3f" % [gather.split_seconds, steps * STEP])
	expect(not node.visible and node_opacity[0] <= 0.001, "the node is gone after the split, opacity %.3f" % node_opacity[0])
	expect(absf(yield_opacity[0] - 1.0) < 1e-4 and yield_node.global_transform.is_equal_approx(yield_node.global_transform.orthonormalized()), "the yield is fully shown at its placed scale")
	steps = run_until(gather, GatherNodeAnimation.Phase.EMPTY, 200)
	expect(absf(steps * STEP - (gather.yield_seconds + gather.despawn_seconds)) <= 2.0 * STEP, "yield stays then despawns, took %.3f" % (steps * STEP))
	expect(not yield_node.visible and yield_opacity[0] <= 0.001, "the yield despawns, opacity %.3f" % yield_opacity[0])
	steps = run_until(gather, GatherNodeAnimation.Phase.DONE, 200)
	expect(absf(steps * STEP - (gather.empty_seconds + gather.regrow_seconds)) <= 2.0 * STEP, "respawn wait and regrow, took %.3f" % (steps * STEP))
	expect(node.visible and node_opacity[0] == 1.0, "the node regrows fully opaque")
	expect(node.global_transform.is_equal_approx(placed), "the node regrows at its placed transform")
	print("GATHER_NODE_ANIMATION_TEST %s failures=%d" % ["PASS" if failures == 0 else "FAIL", failures])
	quit(1 if failures > 0 else 0)
