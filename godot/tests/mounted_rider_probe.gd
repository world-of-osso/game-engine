extends RefCounted
## Read the rendered rider after the world pose pass; do not change animation or IK.

const FOOT_ATTACHMENTS := [47, 48]
const MOUNT_CLIP := 91
# Human Male HD 1011653, base variation of Mount; measured before world foot IK.
const BROWN_HORSE_KNEES := [74.13, 76.35]
# Mount 6 / display 2404 / CreatureModelData 216, MountHeight, in yards.
const BROWN_HORSE_SADDLE := 1.98562455
const KNEE_TOLERANCE_DEGREES := 0.15
const ROOT_TOLERANCE_YARDS := 0.002

static func brown_horse_failure(rider: Dictionary) -> String:
	if not rider.has("seat_above_unit_yd"):
		return "Brown Horse rider is not on MountMain"
	if not str(rider.rider_asset).ends_with("/1011653.m2"):
		return "Brown Horse pose reference needs Human Male HD 1011653"
	var animation: Dictionary = rider.animation
	if animation.source != MOUNT_CLIP or animation.sequence != MOUNT_CLIP:
		return "Rider does not sample Mount: %s" % animation
	if rider.action != -1 or animation.incoming_weight < 0.999:
		return "Rider is not in the settled base pose"
	if absf(rider.seat_above_unit_yd - BROWN_HORSE_SADDLE) > ROOT_TOLERANCE_YARDS:
		return "MountMain height disagrees with Brown Horse: %s" % rider.seat_above_unit_yd
	var skeleton_origin: Array = rider.skeleton_origin_in_rider
	if vec3(skeleton_origin).length() > ROOT_TOLERANCE_YARDS:
		return "Rider skeleton displaced from saddle: %s" % [skeleton_origin]
	var legs: Array = rider.joints_in_rider.get("legs", [])
	if legs.size() != BROWN_HORSE_KNEES.size():
		return "Could not measure both rider legs"
	for index in BROWN_HORSE_KNEES.size():
		var bend: float = legs[index].bend_deg
		if absf(bend - BROWN_HORSE_KNEES[index]) > KNEE_TOLERANCE_DEGREES:
			return "Leg %d bends %.2f degrees, expected %.2f" % [index, bend, BROWN_HORSE_KNEES[index]]
	return ""

static func sample(unit: Node3D) -> Dictionary:
	var rider := unit.find_child("PlayerModel", true, false) as Node3D
	if rider == null:
		return {}
	var skeleton := rider.get_node("Skeleton3D") as Skeleton3D
	var animation := rider.get_node("M2Animation") as WowAnimationPlayer
	var parent := rider.get_parent() as Node3D
	var result := {"animation": animation.animation_trace(), "action": animation.current_action_id(),
		"rider_asset": rider.get_meta("m2_source_path", ""), "rider_parent": str(parent.get_path()),
		"rider_root_world": components(rider.global_position), "skeleton_root_world": components(skeleton.global_position),
		"skeleton_origin_in_rider": components(rider.to_local(skeleton.global_position)),
		"joints_in_rider": sample_legs(skeleton, rider.global_transform)}
	if parent.name == &"Attachment0":
		result.merge(sample_mount_main(parent, unit))
	return result

static func sample_mount_main(seat: Node3D, unit: Node3D) -> Dictionary:
	var attachment := seat.get_parent() as BoneAttachment3D
	var model := attachment.get_parent().get_parent() as Node3D
	return {"seat_bone": attachment.bone_idx, "seat_bone_offset": components(seat.position),
		"seat_world": components(seat.global_position), "seat_in_mount": components(model.to_local(seat.global_position)),
		"seat_above_unit_yd": seat.global_position.y - unit.global_position.y}

static func sample_legs(skeleton: Skeleton3D, rider_transform: Transform3D) -> Dictionary:
	var feet := foot_bones(skeleton)
	if feet.size() != 2:
		return {"error": "Foot attachment bone absent"}
	var left := path_to_root(skeleton, feet[47])
	var right := path_to_root(skeleton, feet[48])
	var pelvis := -1
	for bone in left:
		if bone in right:
			pelvis = bone
			break
	assert(pelvis >= 0)
	var frame := rider_transform.affine_inverse() * skeleton.global_transform
	return {"pelvis_bone": pelvis, "pelvis": components(frame * skeleton.get_bone_global_pose(pelvis).origin),
		"legs": [sample_leg(skeleton, frame, left, pelvis), sample_leg(skeleton, frame, right, pelvis)]}

static func sample_leg(skeleton: Skeleton3D, frame: Transform3D, path: Array[int], pelvis: int) -> Dictionary:
	var depth := path.find(pelvis)
	assert(depth >= 3)
	var indices := [path[depth - 1], path[depth - 2], path[0]]
	var hip: Vector3 = frame * skeleton.get_bone_global_pose(indices[0]).origin
	var knee: Vector3 = frame * skeleton.get_bone_global_pose(indices[1]).origin
	var foot: Vector3 = frame * skeleton.get_bone_global_pose(indices[2]).origin
	return {"bones": indices, "hip": components(hip), "knee": components(knee), "foot": components(foot),
		"bend_deg": rad_to_deg((knee - hip).angle_to(foot - knee))}

static func foot_bones(skeleton: Skeleton3D) -> Dictionary:
	var table: PackedFloat32Array = skeleton.get_meta("m2_attachments", PackedFloat32Array())
	var feet := {}
	# The loader's metadata is [attachment ID, bone index, offset x, y, z].
	for index in range(0, table.size(), 5):
		var attachment := int(table[index])
		if attachment in FOOT_ATTACHMENTS:
			feet[attachment] = int(table[index + 1])
	return feet

static func path_to_root(skeleton: Skeleton3D, foot: int) -> Array[int]:
	var path: Array[int] = []
	var bone := foot
	while bone >= 0:
		path.append(bone)
		bone = skeleton.get_bone_parent(bone)
	return path

static func components(value: Vector3) -> Array:
	return [value.x, value.y, value.z]

static func vec3(value: Array) -> Vector3:
	return Vector3(value[0], value[1], value[2])
