shader_type spatial;
render_mode unshaded, blend_add, cull_disabled, depth_draw_never, fog_disabled;

// INFERRED ShadowyEffect approximation. This material is attached only to the affected
// unit's M2 meshes, so these regular uniforms do not use Godot's global instance buffer.
uniform vec3 shadowy_primary_color = vec3(1.0, 0.702, 0.0);
uniform vec3 shadowy_secondary_color = vec3(1.0, 0.894, 0.604);
uniform float shadowy_inner_strength = 1.0;
uniform float shadowy_outer_strength = 1.0;
uniform float shadowy_strength = 0.0;

vec3 gamma_to_linear(vec3 gamma_color) {
	vec3 low = gamma_color / 12.92;
	vec3 high = pow((max(gamma_color, vec3(0.0)) + 0.055) / 1.055, vec3(2.4));
	return mix(high, low, lessThanEqual(gamma_color, vec3(0.04045)));
}

void fragment() {
	vec3 normal = normalize(FRONT_FACING ? NORMAL : -NORMAL);
	float rim = 1.0 - clamp(dot(normal, normalize(VIEW)), 0.0, 1.0);
	vec3 primary = gamma_to_linear(shadowy_primary_color) * shadowy_inner_strength;
	vec3 secondary = gamma_to_linear(shadowy_secondary_color) * shadowy_outer_strength;
	ALBEDO = mix(primary, secondary, rim);
	ALPHA = clamp(rim * shadowy_strength, 0.0, 1.0);
}
