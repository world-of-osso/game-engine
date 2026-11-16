// A falling rain drop or snow flake: a quad facing the camera around the world up axis
// (a streak stays vertical), drawn additively from textures/weather/raindrop01.blp or
// snowflake01.blp. Those textures are faint intensity masks (raindrop01's alpha peaks at
// 39/255), so the mask is normalised by its peak and tinted by the scene light. Nothing
// falls under a survival base's roof (`survival_snow_open`, game-server spec 12 "Roofs and
// heights").
shader_type spatial;
render_mode unshaded, cull_disabled, blend_add, depth_draw_never, shadows_disabled, fog_disabled;

uniform sampler2D drop_texture : source_color, filter_linear_mipmap, repeat_disable;
// The texture's highest alpha: its mask reaches 1 there.
uniform float mask_peak = 1.0;
// Quad size in yards: width, length.
uniform vec2 size = vec2(0.075, 0.6);
// Colour and strength, in display (sRGB) space; set when the light changes.
uniform vec4 tint : source_color = vec4(0.7, 0.75, 0.8, 0.5);
// Snow flakes face the camera fully instead of only around the up axis.
uniform bool face_camera = false;
// Drops fade out this close to the eye (yards), where a streak would fill the view.
uniform vec2 near_fade = vec2(1.5, 4.0);

#include "res://shaders/survival_snow.gdshaderinc"

varying float eye_distance;
varying float open_sky;

void vertex() {
	vec3 center = (MODEL_MATRIX * vec4(0.0, 0.0, 0.0, 1.0)).xyz;
	vec3 to_camera = CAMERA_POSITION_WORLD - center;
	vec3 up = vec3(0.0, 1.0, 0.0);
	vec3 right = normalize(cross(up, to_camera));
	if (face_camera) {
		up = normalize(cross(to_camera, right));
	}
	eye_distance = length(to_camera);
	open_sky = survival_snow_open(center);
	vec3 world = center + right * VERTEX.x * size.x + up * VERTEX.y * size.y;
	POSITION = PROJECTION_MATRIX * VIEW_MATRIX * vec4(world, 1.0);
}

void fragment() {
	if (open_sky < 0.5) {
		discard;
	}
	float mask = clamp(texture(drop_texture, UV).a / mask_peak, 0.0, 1.0);
	ALBEDO = tint.rgb;
	ALPHA = tint.a * mask * smoothstep(near_fade.x, near_fade.y, eye_distance);
}
