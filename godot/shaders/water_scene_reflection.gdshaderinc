// Opaque-scene SSR on Forward+ (reverse Z). The water shader already requires the
// opaque color and depth copies for transmission; SSR does not add a render pass.
const float WATER_REFLECTION_RANGE = 110.0; // yards from the reflecting fragment
const float WATER_REFLECTION_VIEW_LIMIT = 250.0; // yards from the camera; skip the horizon
const int WATER_REFLECTION_STEPS = 14;

// View-space ray points are homogeneous clip_start + distance * clip_direction.
// Test in raw reverse Z; only the final candidate needs a view-space reconstruction.
vec3 reflection_screen_position(vec4 clip) {
	vec3 ndc = clip.xyz / clip.w;
	return vec3(ndc.xy * 0.5 + 0.5, ndc.z);
}

bool reflection_sample_in_frame(vec3 screen) {
	return all(greaterThan(screen, vec3(0.0))) && all(lessThan(screen, vec3(1.0)));
}

vec4 trace_water_reflection(vec3 surface, vec3 ray, vec3 up, mat4 projection, mat4 inverse_projection) {
	vec4 clip_start = projection * vec4(surface, 1.0);
	vec4 clip_direction = projection * vec4(ray, 0.0);
	float previous = 0.0;
	float distance = 0.22;
	for (int i = 0; i < WATER_REFLECTION_STEPS; i++) {
		vec4 clip = clip_start + clip_direction * distance;
		if (clip.w <= 0.0) { break; }
		vec3 screen = reflection_screen_position(clip);
		if (!reflection_sample_in_frame(screen)) { break; }
		float raw = textureLod(depth_texture, screen.xy, 0.0).r;
		if (raw > screen.z) {
			float low = previous;
			float high = distance;
			for (int refine = 0; refine < 4; refine++) {
				float middle = (low + high) * 0.5;
				vec3 probe = reflection_screen_position(clip_start + clip_direction * middle);
				float probe_raw = textureLod(depth_texture, probe.xy, 0.0).r;
				if (probe_raw > probe.z) {
					high = middle;
					screen = probe;
					raw = probe_raw;
				} else {
					low = middle;
				}
			}
			vec4 view = inverse_projection * vec4(screen.xy * 2.0 - 1.0, raw, 1.0);
			vec3 hit = view.xyz / view.w;
			float gap = hit.z - (surface.z + ray.z * high);
			// A depth discontinuity (foreground) is not a ray hit. A submerged sample
			// belongs to transmission even if the depth interval made it look like a hit.
			if (gap > 1.1 || dot(hit - surface, up) <= 0.025) { break; }
			vec2 edge = min(screen.xy, 1.0 - screen.xy);
			float confidence = smoothstep(0.0, 0.045, min(edge.x, edge.y));
			confidence *= 1.0 - smoothstep(0.65, 1.0, high / WATER_REFLECTION_RANGE);
			return vec4(textureLod(screen_texture, screen.xy, 0.0).rgb, confidence);
		}
		previous = distance;
		distance = min(distance * 1.48 + 0.25, WATER_REFLECTION_RANGE);
	}
	return vec4(0.0);
}

vec3 mix_water_scene_reflection(vec3 base, vec3 surface, vec3 normal, vec3 up,
		mat4 projection, mat4 inverse_projection) {
	float view_distance = length(surface);
	if (view_distance >= WATER_REFLECTION_VIEW_LIMIT) { return base; }
	vec3 incoming = surface / view_distance;
	float facing = 1.0 - clamp(dot(-incoming, normal), 0.0, 1.0);
	vec3 ray = reflect(incoming, normal);
	if (facing < 0.22 || dot(ray, up) <= 0.0) { return base; }
	vec4 reflected = trace_water_reflection(surface, ray, up, projection, inverse_projection);
	float reflectance = 0.02 + 0.98 * pow(facing, 5.0);
	float fade = 1.0 - smoothstep(0.72, 1.0, view_distance / WATER_REFLECTION_VIEW_LIMIT);
	return mix(base, reflected.rgb, reflected.a * reflectance * fade);
}
