extends Node
## Scripted felling of one placed tree: each chop shakes it about its trunk base, the fall
## hinges it about that base onto the slope with a landing bounce, and after a rest it fades
## and sinks. Motion only: the caller plays the art (chips, dust, sounds, stump and logs) from
## the signals, so the same node fells any placed model.
##
## Prototype (tree-felling, 2026-11-16): no retail tree is felled by script; WoW's own felled
## trees are authored M2 animations (`creature/tree/ashenvaletreefalling01.m2`).

signal chopped(index: int)
signal fall_started
signal landed
signal fade_started
signal finished

enum Phase { STANDING, FALLING, BOUNCING, RESTING, FADING, DONE }

const UP := Vector3.UP
## The lean the simulated rod is released from, in radians: a rod balanced upright never tips.
## The fall plays the rod's progress from this lean to the landing over 0 to the landing angle,
## so the tree leaves upright without a jump.
const START_LEAN := 0.1

@export var shake_degrees := 1.5
@export var shake_hz := 4.5
@export var shake_damping := 7.0
@export var fall_seconds := 2.0
@export var bounce_degrees := 2.5
@export var bounce_seconds := 0.55
## From landing to the start of the fade, bounce included.
@export var rest_seconds := 3.0
@export var fade_seconds := 1.5
## How far the trunk sinks along the ground normal while it fades, in yards.
@export var sink_depth := 1.5

var phase := Phase.STANDING
var chops := 0

var _target: Node3D
var _start: Transform3D
var _pivot: Vector3
var _fall_axis: Vector3
var _rest_angle := 0.0
var _ground_normal := UP
var _fade: Callable
var _shake_time := INF
var _time := 0.0
## Normalised rod fall: `_fall_curve[i]` is the angle fraction at time fraction i / (size - 1).
var _fall_curve := PackedFloat32Array()

## `pivot` is the trunk base, `fall_direction` the horizontal direction the crown falls,
## `rest` the landing angle from upright (see `landing_angle`) and `ground_normal` the slope the
## fallen tree sinks into. `fade` receives the tree's opacity, 1 to 0.
func setup(target: Node3D, pivot: Vector3, fall_direction: Vector3, rest: float,
		ground_normal: Vector3, fade: Callable) -> void:
	_target = target
	_start = target.global_transform
	_pivot = pivot
	var direction := Vector3(fall_direction.x, 0.0, fall_direction.z).normalized()
	_fall_axis = UP.cross(direction).normalized()
	_ground_normal = ground_normal.normalized()
	_rest_angle = rest
	_fade = fade
	_fall_curve = rod_fall_curve(_rest_angle)
	phase = Phase.STANDING
	chops = 0
	_shake_time = INF
	_time = 0.0
	target.visible = true
	_apply(0.0, Vector3.ZERO)
	_fade.call(1.0)

## One chop: a damped shake about the base in the fall plane; the axe swings from the far side.
func chop() -> void:
	chops += 1
	_shake_time = 0.0
	chopped.emit(chops)

func fell() -> void:
	phase = Phase.FALLING
	_time = 0.0
	fall_started.emit()

## The first angle from upright at which the falling model touches the ground. `points` are
## the model's vertices above the cut in the fall plane, (x along the fall direction, y up)
## from the pivot; `ground[i]` is the terrain height above the pivot at x = i * `spacing`.
## Whatever touches first, crown or trunk, holds the tree up on that slope.
static func landing_angle(points: PackedVector2Array, ground: PackedFloat32Array,
		spacing: float) -> float:
	var angle := 0.0
	while angle < PI * 0.75:
		angle += deg_to_rad(0.25)
		var turn_cos := cos(angle)
		var turn_sin := sin(angle)
		for point in points:
			var x := point.y * turn_sin + point.x * turn_cos
			var y := point.y * turn_cos - point.x * turn_sin
			if x < 0.0:
				continue
			var at := x / spacing
			var low := mini(int(floor(at)), ground.size() - 1)
			var high := mini(low + 1, ground.size() - 1)
			if y <= lerpf(ground[low], ground[high], at - low):
				return angle
	return angle

## A rigid rod pivoting on its base: theta'' = k sin(theta), released from START_LEAN. The
## curve is its progress to `final_angle`, time-normalised so `fall_seconds` sets the duration
## and the shape stays the rod's slow tip then accelerating drop.
static func rod_fall_curve(final_angle: float) -> PackedFloat32Array:
	var samples := PackedFloat32Array()
	var angle := START_LEAN
	var speed := 0.0
	var step := 0.0005
	samples.append(0.0)
	while angle < final_angle:
		speed += sin(angle) * step
		angle += speed * step
		samples.append((angle - START_LEAN) / (final_angle - START_LEAN))
	samples[samples.size() - 1] = 1.0
	var curve := PackedFloat32Array()
	curve.resize(121)
	for i in curve.size():
		var at := float(i) / (curve.size() - 1) * (samples.size() - 1)
		var low := int(floor(at))
		var high := mini(low + 1, samples.size() - 1)
		curve[i] = lerpf(samples[low], samples[high], at - low)
	return curve

func _sample_fall(t: float) -> float:
	var at := clampf(t, 0.0, 1.0) * (_fall_curve.size() - 1)
	var low := int(floor(at))
	var high := mini(low + 1, _fall_curve.size() - 1)
	return lerpf(_fall_curve[low], _fall_curve[high], at - low)

func _process(delta: float) -> void:
	advance(delta)

## Advances the felling by `delta` seconds; fixtures call it with a fixed step.
func advance(delta: float) -> void:
	if _target == null or phase == Phase.DONE:
		return
	_time += delta
	_shake_time += delta
	match phase:
		Phase.STANDING:
			var decay := exp(-shake_damping * _shake_time)
			_apply(deg_to_rad(shake_degrees) * decay * sin(TAU * shake_hz * _shake_time), Vector3.ZERO)
		Phase.FALLING:
			_apply(_rest_angle * _sample_fall(_time / fall_seconds), Vector3.ZERO)
			if _time >= fall_seconds:
				_enter(Phase.BOUNCING)
				landed.emit()
		Phase.BOUNCING:
			# Two decaying rebounds off the crown, then rest on the slope.
			var t := _time / bounce_seconds
			var lift := deg_to_rad(bounce_degrees) * absf(sin(TAU * t)) * exp(-3.0 * t)
			_apply(_rest_angle - lift, Vector3.ZERO)
			if _time >= bounce_seconds:
				_enter(Phase.RESTING)
		Phase.RESTING:
			_apply(_rest_angle, Vector3.ZERO)
			if _time >= rest_seconds - bounce_seconds:
				_enter(Phase.FADING)
				fade_started.emit()
		Phase.FADING:
			var eased := fade_amount()
			_apply(_rest_angle, -_ground_normal * sink_depth * eased)
			_fade.call(1.0 - eased)
			if _time >= fade_seconds:
				_enter(Phase.DONE)
				_target.visible = false
				finished.emit()

## The fade's eased progress: 0 until the fade starts, 1 once the tree is gone. Remains that
## replace the tree fade in by it.
func fade_amount() -> float:
	match phase:
		Phase.FADING:
			var t := clampf(_time / fade_seconds, 0.0, 1.0)
			return t * t * (3.0 - 2.0 * t)
		Phase.DONE:
			return 1.0
	return 0.0

func _enter(next: Phase) -> void:
	phase = next
	_time = 0.0

## Turns the placed transform by `angle` about the fall axis through the trunk base.
func _apply(angle: float, offset: Vector3) -> void:
	var turn := Basis(_fall_axis, angle) if absf(angle) > 0.0 else Basis.IDENTITY
	var rotated := Transform3D(turn, _pivot) * Transform3D(Basis.IDENTITY, -_pivot) * _start
	rotated.origin += offset
	_target.global_transform = rotated
