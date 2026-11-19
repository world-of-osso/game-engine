extends SceneTree
func _initialize() -> void:
    call_deferred("run")
func run() -> void:
    root.content_scale_size = Vector2i.ZERO
    root.size = Vector2i(1600,900)
    var output := OS.get_environment("GLUE_MENUS_CAPTURE_PATH")
    for forever in [true]:
        var ui = ClassDB.instantiate("RegistryUi")
        root.add_child(ui)
        var error = ui.call("show_buttonfit_service_preview","options:interface",forever)
        if error != "":
            fail(error)
            return
        for frame in range(120):
            await process_frame
            await RenderingServer.frame_post_draw
        var dropdown := ui.find_child("Choicestatus_text_display",true,false) as Control
        if not dropdown or dropdown.size != Vector2(220,25):
            fail("SettingsDropdownControlMixin width220 / WowStyle2 height25 missing")
            return
        var background := ui.find_child("Choicestatus_text_displayBackground",true,false) as Control
        if not background or background.mouse_filter != Control.MOUSE_FILTER_IGNORE:
            fail("Decorative dropdown Background must not intercept pointer events")
            return
        await click(ui,"Choicestatus_text_display")
        if not ui.find_child("OptionsChoicePopupstatus_text_display",true,false):
            fail("Dropdown click did not open radio popup")
            return
        await click(ui,"Choiceencounter_view")
        if ui.find_child("OptionsChoicePopupstatus_text_display",true,false) or not ui.find_child("OptionsChoicePopupencounter_view",true,false):
            fail("Only one Options menu may be open")
            return
        if not await verify_hover(ui, "encounter_view", 1, output):
            return
        await click(ui,"Choicestatus_text_display")
        if not await verify_hover(ui, "status_text_display", 1, ""):
            return
        for frame in range(30):
            await process_frame
            await RenderingServer.frame_post_draw
        var name := "final-options-radio-%s.png" % ["forever" if forever else "modern"]
        if root.get_texture().get_image().save_png(output.path_join(name)) != OK:
            fail("Cannot save " + name)
            return
        await click(ui,"Choicestatus_text_display1Hit")
        if ui.call("pop_action") != "options_toggle:status_text_display:1" or ui.find_child("OptionsChoicePopupstatus_text_display",true,false):
            fail("Selection must forward existing action and close")
            return
        await click(ui,"Choicestatus_text_display")
        var escape := InputEventKey.new()
        escape.keycode = KEY_ESCAPE
        escape.pressed = true
        root.push_input(escape,true)
        await process_frame
        if ui.find_child("OptionsChoicePopupstatus_text_display",true,false) or not ui.find_child("OptionsRoot",true,false):
            fail("Escape must close popup, not Options")
            return
        await click(ui,"Choicestatus_text_display")
        await click_at(ui,Vector2(20,20))
        if ui.find_child("OptionsChoicePopupstatus_text_display",true,false):
            fail("Outside click must close popup")
            return
        print("PASS: native one-open/select/Escape/outside Options popup ","forever" if forever else "modern")
        ui.queue_free()
        await process_frame
    quit(0)
func verify_hover(ui: Node, key: String, value: int, output: String) -> bool:
    var prefix := "Choice%s%dHit" % [key, value]
    var row := ui.find_child(prefix, true, false) as Control
    var glow := ui.find_child(prefix + "Highlight", true, false) as Control
    var label := ui.find_child(prefix + "Text", true, false) as Control
    var radio := ui.find_child(prefix + "Box", true, false) as Control
    await motion(ui, Vector2(20, 20))
    if not row or not glow or not label or not radio or glow.is_visible_in_tree():
        fail("Menu hover must start hidden: " + prefix)
        return false
    var bounds := row.get_global_rect()
    var sample := Vector2i(bounds.position + bounds.size * Vector2(0.7, 0.5))
    await RenderingServer.frame_post_draw
    var unhovered := root.get_texture().get_image().get_pixelv(sample)
    await motion(ui, bounds.get_center())
    if not glow.is_visible_in_tree() or glow.get_global_rect() != bounds or glow.z_index >= mini(label.z_index, radio.z_index):
        fail("Menu hover must fill its row, behind the text and radio: " + prefix)
        return false
    var image := await capture_drawn_glow(sample, unhovered)
    if not image:
        fail("Gold hover art did not reach the viewport: " + prefix)
        return false
    if not output.is_empty():
        var popup := ui.find_child("OptionsChoicePopup" + key, true, false) as Control
        var trigger := ui.find_child("Choice" + key, true, false) as Control
        var rect := popup.get_global_rect().merge(trigger.get_global_rect()).grow(12)
        var crop := image.get_region(Rect2i(rect).intersection(Rect2i(Vector2i.ZERO, image.get_size())))
        crop.resize(crop.get_width() * 3, crop.get_height() * 3, Image.INTERPOLATE_NEAREST)
        if crop.save_png(output.path_join("encounter-timeline-hover-3x.png")) != OK:
            fail("Cannot save encounter dropdown crop")
            return false
    await motion(ui, Vector2(20, 20))
    if glow.is_visible_in_tree():
        fail("Menu hover stays visible after leaving: " + prefix)
        return false
    row.grab_focus()
    await process_frame
    ui.call("sync_input")
    if not row.has_focus() or not glow.is_visible_in_tree():
        fail("Keyboard focus must still highlight the menu row: " + prefix)
        return false
    row.release_focus()
    await process_frame
    ui.call("sync_input")
    return true

# The registry can show the region before the asynchronous art reaches a rendered frame.
func capture_drawn_glow(sample: Vector2i, unhovered: Color) -> Image:
    for frame in range(60):
        await process_frame
        await RenderingServer.frame_post_draw
        var image := root.get_texture().get_image()
        var pixel := image.get_pixelv(sample)
        if pixel.r - unhovered.r > 0.1 and pixel.g - unhovered.g > 0.1:
            return image
    return null

func motion(ui: Node, point: Vector2) -> void:
    var event := InputEventMouseMotion.new()
    event.position = point
    event.global_position = point
    root.push_input(event, true)
    await process_frame
    ui.call("sync_input")
    await process_frame

func click(ui: Node, name: String) -> void:
    var button := ui.find_child(name,true,false) as Control
    if not button:
        fail("Missing " + name)
        return
    await click_at(ui,button.get_global_rect().get_center())
func click_at(ui: Node, point: Vector2) -> void:
    for down in [true,false]:
        var event := InputEventMouseButton.new()
        event.position = point
        event.button_index = MOUSE_BUTTON_LEFT
        event.pressed = down
        root.push_input(event,true)
        await process_frame
    ui.call("sync_input")
    await process_frame
func fail(message: String) -> void:
    push_error(message)
    quit(1)
