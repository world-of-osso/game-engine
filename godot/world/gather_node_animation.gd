extends Node
## Scripted gathering of a lumber node (prototype option B, 2026-11-16): each chop jolts the
## node, the last chop splits it into a yield model (the node shrinks and fades while the yield
## pops in), the yield despawns as if looted, and after a respawn wait the node regrows. Motion
## and opacity only: the caller plays chips, dust and sounds from the signals.
##
## No retail lumber node is animated this way: retail gathering nodes despawn on loot and
## respawn server-side with no transition.

signal chopped(index: int)
signal split_started
signal yield_despawning
signal regrow_started
signal regrown

enum Phase { IDLE, SPLITTING, YIELD, DESPAWNING, EMPTY, REGROWING, DONE }

@export var shake_degrees := 1.0
@export var shake_hz := 7.0
@export var shake_damping := 10.0
@export var split_seconds := 0.8
## How small the node gets while it fades out during the split.
@export var split_scale := 0.55
@export var yield_seconds := 2.3
@export var despawn_seconds := 1.0
## The respawn wait, compressed for viewing.
@export var empty_seconds := 1.0
@export var regrow_seconds := 1.5
## The node regrows from this scale to its placed scale.
@export var regrow_from_scale := 0.85

var phase := Phase.IDLE
var chops := 0

var _node: Node3D
var _node_start: Transform3D
var _node_fade: Callable
var _yield: Node3D
var _yield_start: Transform3D
var _yield_fade: Callable
var _pivot: Vector3
var _shake_axis := Vector3.RIGHT
var _shake_time := INF
var _time := 0.0

## `pivot` is the ground point the node shrinks to and regrows from; `hit_direction` the
## horizontal direction the axe swings in. The yield model is placed by the caller at its
## final transform and is hidden until the split.
func setup(node: Node3D, pivot: Vector3, hit_direction: Vector3, node_fade: Callable,
		yield_node: Node3D, yield_fade: Callable) -> void:
	_node = node
	_node_start = node.global_transform
	_node_fade = node_fade
	_yield = yield_node
	_yield_start = yield_node.global_transform
	_yield_fade = yield_fade
	_pivot = pivot
	var direction := Vector3(hit_direction.x, 0.0, hit_direction.z).normalized()
	_shake_axis = Vector3.UP.cross(direction).normalized()
	phase = Phase.IDLE
	chops = 0
	_shake_time = INF
	_time = 0.0
	_node.visible = true
	_node_fade.call(1.0)
	_place(_node, _node_start, 1.0, 0.0)
	_yield.visible = false
	_yield_fade.call(0.0)

func chop() -> void:
	chops += 1
	_shake_time = 0.0
	chopped.emit(chops)

func split() -> void:
	_enter(Phase.SPLITTING)
	_yield.visible = true
	split_started.emit()

static func smooth(t: float) -> float:
	t = clampf(t, 0.0, 1.0)
	return t * t * (3.0 - 2.0 * t)

## Ease-out with a small overshoot past 1, for the yield popping in.
static func pop(t: float) -> float:
	t = clampf(t, 0.0, 1.0)
	var c := 1.70158
	return 1.0 + (c + 1.0) * pow(t - 1.0, 3.0) + c * pow(t - 1.0, 2.0)

func _process(delta: float) -> void:
	advance(delta)

## Advances the gathering by `delta` seconds; fixtures call it with a fixed step.
func advance(delta: float) -> void:
	if _node == null or phase == Phase.DONE:
		return
	_time += delta
	_shake_time += delta
	match phase:
		Phase.IDLE:
			var decay := exp(-shake_damping * _shake_time)
			_place(_node, _node_start, 1.0, deg_to_rad(shake_degrees) * decay * sin(TAU * shake_hz * _shake_time))
		Phase.SPLITTING:
			var t := _time / split_seconds
			_place(_node, _node_start, lerpf(1.0, split_scale, smooth(t)), 0.0)
			_node_fade.call(1.0 - smooth(t))
			_place(_yield, _yield_start, maxf(pop(t), 0.05), 0.0)
			_yield_fade.call(smooth(t * 2.0))
			if _time >= split_seconds:
				_node.visible = false
				_place(_yield, _yield_start, 1.0, 0.0)
				_enter(Phase.YIELD)
		Phase.YIELD:
			if _time >= yield_seconds:
				_enter(Phase.DESPAWNING)
				yield_despawning.emit()
		Phase.DESPAWNING:
			_yield_fade.call(1.0 - smooth(_time / despawn_seconds))
			if _time >= despawn_seconds:
				_yield.visible = false
				_enter(Phase.EMPTY)
		Phase.EMPTY:
			if _time >= empty_seconds:
				_node.visible = true
				_enter(Phase.REGROWING)
				regrow_started.emit()
		Phase.REGROWING:
			var t := smooth(_time / regrow_seconds)
			_place(_node, _node_start, lerpf(regrow_from_scale, 1.0, t), 0.0)
			_node_fade.call(t)
			if _time >= regrow_seconds:
				_node_fade.call(1.0)
				_place(_node, _node_start, 1.0, 0.0)
				_enter(Phase.DONE)
				regrown.emit()

func _enter(next: Phase) -> void:
	phase = next
	_time = 0.0

## `start` scaled by `scale` about the pivot and tilted by `tilt` about the shake axis.
func _place(target: Node3D, start: Transform3D, scale: float, tilt: float) -> void:
	var turn := Basis(_shake_axis, tilt) if absf(tilt) > 0.0 else Basis.IDENTITY
	var about := Transform3D(turn.scaled(Vector3.ONE * scale), _pivot) * Transform3D(Basis.IDENTITY, -_pivot)
	target.global_transform = about * start
