extends SceneTree

# Run with -- --screen loading. Tests the native loader at 1280x720, 1920x1080 and
# 2560x1080, default zone/tip text, and bar easing toward readiness instead of jumping.

const ELEMENTS := [
    "LoadingLogo",
    "LoadingZoneText",
    "LoadingBarBackground",
    "LoadingStatusText",
    "LoadingProgressText",
    "LoadingTipText",
]

func _initialize():
    call_deferred("run")

func run():
    root.size = Vector2i(1280, 720)
    # The game scene installs the atlas catalogs before showing LoadingUI.
    var client := load("res://scenes/client.tscn").instantiate() as Node
    root.add_child(client)
    if not await wait_for_artwork(client, "LoadingUI"):
        fail("The native loading screen did not initialize the art catalogs")
        return
    client.free()
    # A fresh screen isolates the bar's input from the game's readiness reports.
    var ui := ClassDB.instantiate("RegistryUi") as Node
    ui.name = "LoadingFixture"
    root.add_child(ui)
    var error: String = ui.show_loading()
    if error != "" or not await wait_for_artwork(root, "LoadingFixture"):
        fail("Full-resolution glue artwork did not load: " + error)
        return
    var shell = ui.find_child("LoadingBarBackground", true, false)
    if shell == null:
        fail("Authored three-slice shell missing")
        return
    if shell.size != Vector2(610, 32):
        fail("Loading shell bounds differ from authored 610x32")
        return
    var expected_positions = [Vector2(0, 0), Vector2(25, 0), Vector2(585, 0)]
    var expected_sizes = [Vector2(25, 32), Vector2(560, 32), Vector2(25, 32)]
    for index in range(3):
        var part = shell.get_node_or_null("Parts/Part%d" % index)
        if part == null or not part is TextureRect or part.texture == null:
            fail("Loading shell part %d lacks native authored texture" % index)
            return
        if part.position != expected_positions[index] or part.size != expected_sizes[index]:
            fail("Loading shell part %d has incorrect geometry" % index)
            return
        if part.self_modulate != Color.WHITE or part.mouse_filter != Control.MOUSE_FILTER_IGNORE:
            fail("Loading shell part %d changes tint or intercepts input" % index)
            return
    if ui.frame_text("LoadingProgressText") != "0%":
        fail("Loading cannot complete before world readiness")
        return
    if ui.frame_text("LoadingZoneText") != "Entering Elwynn Forest":
        fail("Zone text must default to the shared zone line: '%s'" % ui.frame_text("LoadingZoneText"))
        return
    if not ui.frame_text("LoadingTipText").begins_with("Tip: "):
        fail("Tip text must default to the shared tip line")
        return

    var problem = await fit_problem(ui, Vector2(1280, 720))
    if problem != "":
        fail(problem)
        return
    await capture("GODOT_LOADING_CAPTURE_720")
    problem = await fit_problem(ui, Vector2(1920, 1080))
    if problem != "":
        fail(problem)
        return
    await capture("GODOT_LOADING_CAPTURE_1080")
    problem = await fit_problem(ui, Vector2(2560, 1080))
    if problem != "":
        fail(problem)
        return

    problem = eased_progress_problem(ui)
    if problem != "":
        fail(problem)
        return
    print("PASS: loading art/shell, uniform fit at three viewport sizes, default zone/tip, eased progress")
    ui.free()
    quit(0)

func fit_problem(ui, size: Vector2) -> String:
    root.size = Vector2i(size)
    var error = ui.sync_input()
    if error != "":
        return error
    for frame in range(2):
        await process_frame
    var viewport = Rect2(Vector2.ZERO, size)
    var rects = {}
    for name in ELEMENTS:
        var node = ui.find_child(name, true, false)
        if node == null or not node.is_visible_in_tree():
            return "%s missing at %s" % [name, size]
        var rect: Rect2 = node.get_global_rect()
        if not viewport.encloses(rect):
            return "%s %s escapes viewport %s" % [name, rect, size]
        rects[name] = rect
    var art := artwork_part(ui)
    var pixels := art.texture.get_size()
    if pixels != Vector2(1536, 1024):
        return "Full-res glue artwork is not 1536x1024: %s" % pixels
    var expected := pixels * minf(size.x / pixels.x, size.y / pixels.y)
    var art_rect := art.get_global_rect()
    if not art_rect.size.is_equal_approx(expected) or not art_rect.get_center().is_equal_approx(viewport.get_center()):
        return "Artwork %s is not centered at uniform scale in %s" % [art_rect, viewport]
    var order = ["LoadingLogo", "LoadingZoneText", "LoadingBarBackground", "LoadingTipText"]
    for index in range(order.size() - 1):
        if rects[order[index]].end.y > rects[order[index + 1]].position.y:
            return "%s overlaps %s at %s" % [order[index], order[index + 1], size]
    var bar: Rect2 = rects["LoadingBarBackground"]
    for inside in ["LoadingStatusText", "LoadingProgressText"]:
        var rect: Rect2 = rects[inside]
        if rect.position.y < bar.position.y or rect.end.y > bar.end.y + 1.0:
            return "%s %s must sit inside the bar %s" % [inside, rect, bar]
    return ""

func artwork_part(ui) -> TextureRect:
    var artwork := ui.find_child("LoadingArtwork", true, false) as Control
    return artwork.get_node_or_null("Parts/Part0") as TextureRect if artwork else null

func wait_for_artwork(host: Node, screen: String) -> bool:
    var deadline := Time.get_ticks_msec() + 120000
    while Time.get_ticks_msec() < deadline:
        await process_frame
        var ui := host.get_node_or_null(screen)
        if ui != null:
            var part := artwork_part(ui)
            if part != null and part.texture != null:
                return true
    return false

# Displayed progress eases at the shared 6%/s rate toward readiness without overshoot.
func eased_progress_problem(ui) -> String:
    var steps = [[80, 1.0, "6%"], [80, 1.0, "12%"], [80, 20.0, "80%"], [80, 1.0, "80%"], [100, 0.5, "83%"]]
    for step in steps:
        var error = ui.advance_loading_progress(step[0], "Loading terrain", step[1])
        if error != "":
            return error
        var shown = ui.frame_text("LoadingProgressText")
        if shown != step[2]:
            return "Progress toward %d after %.1fs shows %s, expected %s" % [step[0], step[1], shown, step[2]]
    if ui.frame_text("LoadingStatusText") != "Loading terrain":
        return "Status text must follow readiness"
    if ui.frame_text("LoadingZoneText") == "" or ui.frame_text("LoadingTipText") == "":
        return "Zone/tip text must survive readiness updates"
    return ""

func capture(variable: String) -> void:
    var output = OS.get_environment(variable)
    if output.is_empty():
        return
    for frame in range(3):
        await process_frame
        await RenderingServer.frame_post_draw
    var image = root.get_texture().get_image()
    if image == null or image.is_empty() or image.save_png(output) != OK:
        push_error("Loading capture failed for " + output)

func fail(message: String):
    printerr(message)
    quit(1)
