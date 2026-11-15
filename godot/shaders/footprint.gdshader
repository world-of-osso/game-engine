// A footprint in snow (game-server docs/specs/survival-mode.md section 10, winter): the
// FootprintTextures.db2 print (textures/footsteps/basefootprint.blp) flat on the ground,
// in the colour of packed snow, tinted by the scene light. The print is a faint black mask
// (basefootprint's alpha peaks at 136/255): only its alpha is used, normalised by its peak.
shader_type spatial;
render_mode unshaded, cull_disabled, blend_mix, depth_draw_never, shadows_disabled, fog_disabled;

uniform sampler2D print_texture : source_color, filter_linear_mipmap, repeat_disable;
// The texture's highest alpha: its mask reaches 1 there.
uniform float mask_peak = 1.0;
// Colour and opacity in display (sRGB) space; set when the light changes.
uniform vec4 tint : source_color = vec4(0.88, 0.91, 0.97, 0.9);

void fragment() {
	vec4 texel = texture(print_texture, UV);
	ALBEDO = tint.rgb;
	ALPHA = tint.a * clamp(texel.a / mask_peak, 0.0, 1.0);
}
