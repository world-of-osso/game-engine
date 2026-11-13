extends SceneTree

var client: Node
var ui: Node
var original_config: String
var config_dir: String

func _initialize():
    call_deferred("run")

func run():
    root.size = Vector2i(1280, 720)
    original_config = OS.get_environment("XDG_CONFIG_HOME")
    config_dir = OS.get_cache_dir().path_join("game-engine-charselect-%d" % OS.get_process_id())
    var options_dir := config_dir.path_join("world-of-osso")
    if DirAccess.make_dir_recursive_absolute(options_dir) != OK:
        fail("Cannot create isolated UI options directory", null)
        return
    OS.set_environment("XDG_CONFIG_HOME", config_dir)
    # GameClient sets the shared atlas data root before this standalone RegistryUi.
    client = load("res://scenes/client.tscn").instantiate()
    root.add_child(client)
    await process_frame
    var login_ui := client.get_node_or_null("LoginUI")
    if login_ui != null:
        login_ui.queue_free()
        await process_frame
    ui = ClassDB.instantiate("RegistryUi")
    root.add_child(ui)
    if not ui.has_method("show_character_select"):
        fail("RegistryUi cannot project authored character selection", ui)
        return
    var error = ui.show_character_select()
    if error != "":
        fail(error, ui)
        return
    await process_frame
    var canvas = ui.get_node("RegistryCanvas")
    var screen = canvas.find_child("CharSelectRoot", true, false)
    var enter = canvas.find_child("EnterWorld", true, false)
    if screen == null or enter == null:
        fail("Missing authored character selection controls", ui)
        return
    if enter.get_node("Parts/Text").text != "Enter World":
        fail("Authored Enter World label changed", ui)
        return
    var viewport_rect := Rect2(Vector2.ZERO, Vector2(root.size))
    var action_rect: Rect2 = enter.get_global_rect()
    if not screen is Control or not screen.size.is_equal_approx(viewport_rect.size) or not viewport_rect.encloses(action_rect):
        fail("Character selection root/action outside viewport: root=" + str(screen.size) + " action=" + str(action_rect), ui)
        return
    if not action_rect.size.is_equal_approx(Vector2(256, 64)):
        fail("Native theme changed authored Enter World dimensions: " + str(action_rect.size), ui)
        return
    var point := action_rect.get_center()
    var press := InputEventMouseButton.new()
    press.position = point
    press.button_index = MOUSE_BUTTON_LEFT
    press.pressed = true
    root.push_input(press, true)
    await process_frame
    var release := InputEventMouseButton.new()
    release.position = point
    release.button_index = MOUSE_BUTTON_LEFT
    release.pressed = false
    root.push_input(release, true)
    await process_frame
    ui.sync_input()
    var enter_sounds: PackedInt32Array = ui.pop_ui_sound_kits()
    if enter_sounds.size() != 1 or enter_sounds[0] != 809:
        fail("Enter World pointer press did not emit SoundKit 809: " + str(enter_sounds), ui)
        return
    if ui.pop_action() != "enter_world":
        fail("Viewport Enter World click did not route authored action", ui)
        return
    var back = canvas.find_child("BackToLogin", true, false)
    back.emit_signal("pressed")
    if ui.pop_ui_sound_kits().size() != 0:
        fail("Programmatic Back action emitted a pointer SoundKit", ui)
        return
    if ui.pop_action() != "back":
        fail("Authored Back action not routed", ui)
        return
    cleanup()
    print("PASS: authored empty character selection and Back action")
    quit(0)

func cleanup() -> void:
    if is_instance_valid(ui):
        ui.free()
    if is_instance_valid(client):
        client.free()
    if original_config.is_empty():
        OS.unset_environment("XDG_CONFIG_HOME")
    else:
        OS.set_environment("XDG_CONFIG_HOME", original_config)
    var options_dir := config_dir.path_join("world-of-osso")
    var options_path := options_dir.path_join("options_settings.ron")
    if FileAccess.file_exists(options_path):
        DirAccess.remove_absolute(options_path)
    if DirAccess.dir_exists_absolute(options_dir):
        DirAccess.remove_absolute(options_dir)
    if DirAccess.dir_exists_absolute(config_dir):
        DirAccess.remove_absolute(config_dir)

func fail(message, _ui):
    printerr(message)
    cleanup()
    quit(1)
