extends SceneTree

const Probe = preload("res://tests/native_footstep_probe.gd")
const FILES := {
	"SoundKit.csv": "ID,VolumeFloat\n42565,0.2\n",
	"FootstepTerrainLookup.csv": "SoundID,SoundIDSplash\n42565,0\n",
	"SoundKitEntry.csv": "SoundKitID,FileDataID,Volume\n42565,1010890,1\n",
}

func _initialize() -> void:
	var directory := ProjectSettings.globalize_path("user://footstep-catalog-omission-%d" % OS.get_process_id())
	if DirAccess.make_dir_recursive_absolute(directory) != OK:
		push_error("Cannot create omission fixture: " + directory)
		quit(1)
		return
	var error := check_catalogs(directory)
	for name in FILES:
		var path := directory.path_join(name)
		if FileAccess.file_exists(path):
			DirAccess.remove_absolute(path)
	DirAccess.remove_absolute(directory)
	if error != "":
		push_error(error)
		quit(1)
		return
	print("PASS: footstep probe reports the exact missing CSV for all three catalog omissions")
	quit(0)

func check_catalogs(directory: String) -> String:
	for name in FILES:
		var path := directory.path_join(name)
		var file := FileAccess.open(path, FileAccess.WRITE)
		if file == null:
			return "Cannot write omission fixture: " + path
		file.store_string(FILES[name])
	for name in FILES:
		var path := directory.path_join(name)
		if DirAccess.remove_absolute(path) != OK:
			return "Cannot omit fixture catalog: " + path
		var error := Probe.new().read_gains(directory)
		if error != "Cannot open footstep catalog %s: %s" % [path, error_string(ERR_FILE_NOT_FOUND)]:
			return "Expected a diagnostic for %s, got %s" % [path, error]
		var file := FileAccess.open(path, FileAccess.WRITE)
		if file == null:
			return "Cannot restore fixture catalog: " + path
		file.store_string(FILES[name])
	return Probe.new().read_gains(directory)
