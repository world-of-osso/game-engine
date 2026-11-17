// Survival rain and snow (game-server docs/specs/survival-mode.md section 10): each drop
// starts at a random place in a box above the emitter, which follows the camera, and
// falls through world space (local_coords off), so moving never drags the rain along.
// Godot integrates VELOCITY itself (particles.glsl).
shader_type particles;

// Half the box's width and depth, and its height, in yards.
uniform float half_width = 30.0;
uniform float height = 24.0;
uniform float fall_speed = 25.0;
// Snow sways sideways by up to this many yards per second.
uniform float sway = 0.0;
// A blizzard's wind: horizontal drift in yards per second (x, z). Drops start upwind by
// half the drift of their fall, so the box stays around the emitter.
uniform vec2 wind = vec2(0.0);

float hash(uint seed) {
	seed = (seed ^ 61u) ^ (seed >> 16u);
	seed *= 9u;
	seed = seed ^ (seed >> 4u);
	seed *= 0x27d4eb2du;
	seed = seed ^ (seed >> 15u);
	return float(seed) / 4294967295.0;
}

void start() {
	uint seed = NUMBER * 747796405u + RANDOM_SEED;
	if (RESTART_POSITION) {
		vec3 offset = vec3(
			(hash(seed) * 2.0 - 1.0) * half_width,
			hash(seed + 1u) * height,
			(hash(seed + 2u) * 2.0 - 1.0) * half_width);
		float fall_secs = height / fall_speed;
		offset.xz -= wind * fall_secs * 0.5;
		TRANSFORM = mat4(1.0);
		TRANSFORM[3].xyz = EMISSION_TRANSFORM[3].xyz + offset;
	}
	if (RESTART_VELOCITY) {
		VELOCITY = vec3(wind.x, -fall_speed * (0.85 + 0.3 * hash(seed + 3u)), wind.y);
	}
	CUSTOM.x = hash(seed + 4u) * 6.2831853;
}

void process() {
	if (sway > 0.0) {
		float phase = CUSTOM.x + TIME * 1.3;
		VELOCITY.x = wind.x + sin(phase) * sway;
		VELOCITY.z = wind.y + cos(phase * 0.7) * sway;
	}
}
