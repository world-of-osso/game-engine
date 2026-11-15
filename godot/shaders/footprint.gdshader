// A footprint in snow (game-server docs/specs/survival-mode.md section 10, winter): the
// FootprintTextures.db2 print (textures/footsteps/basefootprint.blp) on the ground, drawn
// like the client's Footprint pipeline with GxBlend Alpha (SRC_ALPHA, INV_SRC_ALPHA): the
// texture's own black over the ground at its own alpha, which peaks at 136/255
// (survival_environment/footprints.rs cites the client bytes).
shader_type spatial;
render_mode unshaded, cull_disabled, blend_mix, depth_draw_never, shadows_disabled, fog_disabled;

uniform sampler2D print_texture : source_color, filter_linear_mipmap, repeat_disable;

varying vec2 print_uv;

void vertex() {
	// The 1 x 1 plane's +Z is the toe (the texture's top), +X the maker's left. The texture
	// is a right foot (the sole's outer edge, joining ball and heel, is on its right:
	// INFERRED from the mask); custom x = 1 mirrors it for a left foot.
	float left_foot = INSTANCE_CUSTOM.x;
	print_uv = vec2(0.5 + mix(-VERTEX.x, VERTEX.x, left_foot), 0.5 - VERTEX.z);
}

void fragment() {
	vec4 texel = texture(print_texture, print_uv);
	ALBEDO = texel.rgb;
	ALPHA = texel.a;
}
