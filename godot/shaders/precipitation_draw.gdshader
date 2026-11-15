// A falling rain drop or snow flake: a quad facing the camera around the world up axis
// (a streak stays vertical), textured with textures/weather/raindrop01.blp or
// snowflake01.blp and tinted by the scene light, so rain darkens at night.
shader_type spatial;
render_mode unshaded, cull_disabled, blend_mix, depth_draw_never, shadows_disabled, fog_disabled;

uniform sampler2D drop_texture : source_color, filter_linear_mipmap, repeat_disable;
// Quad size in yards: width, length.
uniform vec2 size = vec2(0.075, 0.6);
// Colour and opacity, in display (sRGB) space; set when the light changes.
uniform vec4 tint : source_color = vec4(0.7, 0.75, 0.8, 0.5);
// Snow flakes face the camera fully instead of only around the up axis.
uniform bool face_camera = false;

void vertex() {
	vec3 center = (MODEL_MATRIX * vec4(0.0, 0.0, 0.0, 1.0)).xyz;
	vec3 to_camera = CAMERA_POSITION_WORLD - center;
	vec3 up = vec3(0.0, 1.0, 0.0);
	vec3 right = normalize(cross(up, to_camera));
	if (face_camera) {
		up = normalize(cross(to_camera, right));
	}
	vec3 world = center + right * VERTEX.x * size.x + up * VERTEX.y * size.y;
	POSITION = PROJECTION_MATRIX * VIEW_MATRIX * vec4(world, 1.0);
}

void fragment() {
	vec4 texel = texture(drop_texture, UV);
	ALBEDO = tint.rgb * texel.rgb;
	ALPHA = tint.a * texel.a;
}
