// Snow lying on a survival world (game-server docs/specs/survival-mode.md section 10: snow
// in winter, footprints in it). survival_environment/snow_cover.rs writes the cover, 0..1,
// when its 1/32 step changes. At the project default 0 every caller skips the snow, so
// standard play draws exactly as before.
global uniform float survival_snow_cover;

// Dave Hoskins' hash12: stable at world coordinates in the thousands, unlike sin hashes.
float survival_snow_hash(vec2 cell) {
	vec3 p3 = fract(vec3(cell.xyx) * 0.1031);
	p3 += dot(p3, p3.yzx + 33.33);
	return fract((p3.x + p3.y) * p3.z);
}

float survival_snow_noise(vec2 at) {
	vec2 cell = floor(at);
	vec2 f = fract(at);
	vec2 u = f * f * (3.0 - 2.0 * f);
	float a = survival_snow_hash(cell);
	float b = survival_snow_hash(cell + vec2(1.0, 0.0));
	float c = survival_snow_hash(cell + vec2(0.0, 1.0));
	float d = survival_snow_hash(cell + vec2(1.0, 1.0));
	return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// How much snow lies on a surface facing `world_normal` at `world_position`: level and
// gently sloped tops hold it, steep faces shed it (chosen here, TUNABLE); while the cover
// settles or melts it lies in patches a few yards across.
float survival_snow_weight(vec3 world_normal, vec3 world_position) {
	float holds = smoothstep(0.5, 0.8, world_normal.y);
	float patches = survival_snow_noise(world_position.xz * 0.4) * 0.7
		+ survival_snow_noise(world_position.xz * 2.3) * 0.3;
	return holds * smoothstep(0.0, 0.2, survival_snow_cover * 1.2 - patches);
}

// An authored (sRGB-space, pre-light) colour under snow of `weight`: a cold white keeping a
// little of the surface's own shading (chosen here, TUNABLE). The scene light lights it.
vec3 survival_snowy(vec3 diffuse, float weight) {
	float luma = min(dot(diffuse, vec3(0.299, 0.587, 0.114)), 1.0);
	vec3 snow = vec3(0.78, 0.81, 0.87) * (0.85 + 0.25 * luma);
	return mix(diffuse, snow, weight);
}
