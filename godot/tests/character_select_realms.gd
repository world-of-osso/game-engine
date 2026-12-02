extends SceneTree
# Offline Forever roster through the production RegistryUi and native pointer input.
# REALMS_CAPTURE_PATH is optional for behavior-only runs.

func _initialize() -> void:
    call_deferred("run")

func run() -> void:
    root.content_scale_size = Vector2i.ZERO
    root.size = Vector2i(1920, 1080)
    root.notification(Node.NOTIFICATION_WM_MOUSE_ENTER)
    var ui = ClassDB.instantiate("RegistryUi")
    root.add_child(ui)
    var error: String = ui.show_forever_rosterfix_preview()
    if not require(error.is_empty(), error):
        return
    await settle()
    var roster := character_names(ui)
    var selected: String = ui.frame_text("CharSelectCharacterName")
    if not require(roster.size() == 12 and selected == "Skywinddru", "Expected twelve-character preview roster and selected character"):
        return
    if not require(not shown(ui, "RealmList"), "Realm list was initially open"):
        return
    for close_button in ["CurrentRealmRow", "RealmListOkButton", "RealmListCancelButton", "RealmListCloseButton"]:
        if not await click(ui, "CharSelectRealmsTab"):
            return
        if not require(shown(ui, "RealmList"), "REALMS did not open the list"):
            return
        var rows: Array[Node] = ui.find_children("CurrentRealmRow*", "Button", true, false)
        if not require(rows.size() == 1, "Expected exactly one realm row"):
            return
        if not require(ui.frame_text("CurrentRealmName") == ui.frame_text("CharacterListRealmLabel"), "Realm name differs from character list"):
            return
        if not require(ui.frame_text("CurrentRealmCharacters") == str(roster.size()), "Incorrect realm character count"):
            return
        if not require(ui.frame_text("CurrentRealmType") == "—" and ui.frame_text("CurrentRealmPopulation") == "—", "Unavailable realm data must not be invented"):
            return
        if not require(shown(ui, "CurrentRealmSelected"), "Current realm is not selected"):
            return
        if close_button == "CurrentRealmRow" and not capture(ui):
            return
        if not await click(ui, close_button):
            return
        if not require(not shown(ui, "RealmList"), "Realm list did not close via " + close_button):
            return
        if not require(shown(ui, "CharSelectRoot") and character_names(ui) == roster and ui.frame_text("CharSelectCharacterName") == selected, "Character list or selection changed"):
            return
    print("PASS: REALMS opens exactly one current realm and every dismissal preserves the roster without an account action")
    ui.free()
    quit(0)

func character_names(ui: Node) -> Array[String]:
    var names: Array[String] = []
    for index in range(100):
        var name := "CharCard_%dName" % index
        if ui.find_child(name, true, false) == null:
            break
        names.append(ui.frame_text(name))
    return names

func shown(ui: Node, name: String) -> bool:
    var node := ui.find_child(name, true, false) as Control
    return node != null and node.is_visible_in_tree()

func click(ui: Node, name: String) -> bool:
    var control := ui.find_child(name, true, false) as Control
    if not require(control != null and control.is_visible_in_tree(), "Cannot click " + name):
        return false
    var point := control.get_global_rect().get_center()
    for down in [true, false]:
        var event := InputEventMouseButton.new()
        event.position = point
        event.button_index = MOUSE_BUTTON_LEFT
        event.pressed = down
        root.push_input(event, true)
        await process_frame
    if not require(ui.sync_input() == "", "Native input failed for " + name):
        return false
    var action: String = ui.pop_action()
    if not require(action.is_empty(), "Realm list leaked account action " + action):
        return false
    await settle()
    return true

func settle() -> void:
    for frame in range(5):
        await process_frame
        await RenderingServer.frame_post_draw

func capture(ui: Node) -> bool:
    var output := OS.get_environment("REALMS_CAPTURE_PATH")
    if output.is_empty():
        return true
    var image := root.get_texture().get_image()
    if not require(image.save_png(output.path_join("forever-realms-list.png")) == OK, "Cannot save screenshot"):
        return false
    var panel := ui.find_child("RealmList", true, false) as Control
    var crop := image.get_region(Rect2i(panel.get_global_rect().grow(20)))
    crop.resize(crop.get_width() * 3, crop.get_height() * 3, Image.INTERPOLATE_NEAREST)
    return require(crop.save_png(output.path_join("forever-realms-list-3x.png")) == OK, "Cannot save 3x screenshot")

func require(condition: bool, message: String) -> bool:
    if not condition:
        push_error(message)
        quit(1)
    return condition
