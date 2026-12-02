extends SceneTree

# Offline production Forever preview. Its supplied calendar day is 6.
# The day numeral is baked into the authored atlas; no FontString is needed.
const EXPECTED_REGION := Rect2(93, 106, 21, 19)
var completion = preload("res://tests/completion.gd").new(self, 1)

func _initialize() -> void:
	call_deferred("run_completion")

func settle() -> void:
	for frame in range(8):
		await process_frame
		await RenderingServer.frame_post_draw

func save_enlarged(image: Image, path: String) -> bool:
	image.resize(image.get_width() * 3, image.get_height() * 3, Image.INTERPOLATE_NEAREST)
	return image.save_png(path) == OK

func run_fixture() -> bool:
	root.content_scale_size = Vector2i.ZERO
	root.size = Vector2i(1920, 1080)
	var output := OS.get_environment("MINIMAP_CALENDAR_CAPTURE_PATH")
	if not completion.require(not output.is_empty(), "Capture directory is required"):
		return false
	var ui = ClassDB.instantiate("RegistryUi")
	root.add_child(ui)
	if not completion.require(ui.show_forever_minimap_preview().is_empty(), "Production preview mounted"):
		return false
	await settle()
	var owner := ui.find_child("GameTimeFrame", true, false) as Control
	if not completion.require(owner != null, "Calendar button exists"):
		return false
	var part := owner.get_node_or_null("Parts/Part0") as TextureRect
	if not completion.require(part != null and part.texture != null, "Calendar art loaded"):
		return false
	var art := part.texture as AtlasTexture
	var sheet: Texture2D = art.atlas if art != null else part.texture
	if not completion.require(sheet.get_size() == Vector2(256, 256), "Authored sheet loaded"):
		return false
	# Render the intended day cell independently at the same subpixel alignment,
	# on the same black title background, so the actual numeral pixels can be compared.
	var expected := AtlasTexture.new()
	expected.atlas = sheet
	expected.region = EXPECTED_REGION
	var actual_rect := part.get_global_rect()
	var reference := TextureRect.new()
	reference.texture = expected
	reference.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	reference.stretch_mode = TextureRect.STRETCH_SCALE
	reference.position = Vector2(120 + fposmod(actual_rect.position.x, 1.0), actual_rect.position.y)
	reference.size = actual_rect.size
	var backdrop := ColorRect.new()
	backdrop.color = Color.BLACK
	backdrop.position = reference.position - Vector2(4, 4)
	backdrop.size = reference.size + Vector2(8, 8)
	root.add_child(backdrop)
	root.add_child(reference)
	await settle()
	var image := root.get_texture().get_image()
	var button_pixels := image.get_region(Rect2i(actual_rect))
	var expected_pixels := image.get_region(Rect2i(reference.get_global_rect()))
	var corner := Rect2i(image.get_width() - 260, 0, 260, 40)
	if not completion.require(save_enlarged(image.get_region(corner), output.path_join("corner-3x.png"))):
		return false
	if not completion.require(save_enlarged(button_pixels.duplicate(), output.path_join("day-3x.png"))):
		return false
	if not completion.require(save_enlarged(expected_pixels.duplicate(), output.path_join("authored-day-3x.png"))):
		return false
	var actual_region := art.region if art != null else Rect2(Vector2.ZERO, sheet.get_size())
	print("CALENDAR_REGION actual=", actual_region, " expected=", EXPECTED_REGION, " owner=", owner.get_global_rect())
	if not completion.require(actual_region == EXPECTED_REGION, "Normal art samples the authored day 6 region"):
		return false
	if not completion.require(button_pixels.get_data() == expected_pixels.get_data(), "Rendered day 6 equals the authored numeral pixels"):
		return false
	return completion.case_done()

func run_completion() -> void:
	completion.finish(await run_fixture())
