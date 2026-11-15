shader_type spatial;
const int PROJECTED_THREE_TEXTURE_PIXEL_SHADER = 37;
const int TEXTURE_ADDRESS_BITS_PER_SLOT = 3;
const int TEXTURE_ADDRESS_MASK = 7;
const int TEXTURE_ADDRESS_BORDER = 4;
const int TEXTURE_ADDRESS_WRAP_MASK = 3;
// The binder creates source variants for the authored blend, cull and depth state.
render_mode fog_disabled, specular_disabled, cull_back, blend_mix;
#include "res://shaders/m2_point_light.gdshaderinc"
#include "res://shaders/tree_bend.gdshaderinc"

// Retail M2 batch shading after WebWowViewerCpp 1a8cccb: calcM2VertexMat and
// calcM2FragMaterial (commonM2Material.slang), the mesh colour, texture weights and
// specular-after-light of m2shader_text.slang, and calcLight (commonLightFunctions.slang).
// Textures hold authored bytes and are sampled unconverted, as the reference's UNORM
// textures are; every colour below is authored (gamma) space until blend_output.
uniform sampler2D base_texture : filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2D second_texture : filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2D third_texture : filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2D fourth_texture : filter_linear_mipmap_anisotropic, repeat_enable;
// Three address bits per slot: wrap U, wrap V, and transparent border on both axes.
uniform int texture_address = 0;
// getPixelShaderId / getVertexShaderId (m2Object.cpp).
uniform int pixel_shader = 0;
uniform int vertex_shader = 0;
// Texture transforms of the batch's first two matrix slots: (u, v, 1) -> (u', v', 1).
uniform mat3 texture_matrix_1 = mat3(1.0);
uniform mat3 texture_matrix_2 = mat3(1.0);
// Section-derived map from local vertex position to projected texture coordinates.
uniform vec4 projected_uv_row_1 = vec4(0.0);
uniform vec4 projected_uv_row_2 = vec4(0.0);
// uTexSampleAlpha: the batch's texture weights 0..2.
uniform vec3 texture_weights = vec3(1.0);
// Batch colour track RGB: the combiners' meshColor.
uniform vec3 mesh_color = vec3(1.0);
// meshOpacity: colour alpha times texture weight 0 (unless the batch skips it).
uniform float transparency = 1.0;
// texture_count: how many texture slots the batch resolved, which decides whether its third
// slot takes part in the combiner.
uniform int texture_count = 1;
uniform bool projected_ground_batch = false;
uniform int render_flags = 0;
uniform int gx_blend = 0;
// A unit batch: its shadow fades out over the last tenth of the unit shadow radius
// from the world camera (world.rs WorldUnits::cull_outdoor stops casting past it).
uniform bool unit_shadow_fade = false;
instance uniform vec3 shadowy_primary_color = vec3(0.0);
instance uniform vec3 shadowy_secondary_color = vec3(0.0);
instance uniform float shadowy_inner_strength = 0.0;
instance uniform float shadowy_outer_strength = 0.0;
instance uniform float shadowy_strength = 0.0;
global uniform vec3 unit_shadow_camera;
global uniform float unit_shadow_radius;

#include "res://shaders/scene_light.gdshaderinc"
#include "res://shaders/retail_fog.gdshaderinc"

// WMO doodad interior light (WebWowViewerCpp M2 intLight, m2Object.cpp:1405-1432):
// calcLight mixes interior and exterior light by exterior_blend; 1 is exterior only.
uniform float exterior_blend = 1.0;
uniform vec3 interior_ambient;
uniform vec3 interior_horizon_ambient;
uniform vec3 interior_ground_ambient;
uniform vec3 interior_direct;
// The direction interior light travels: the scene default (-0.30822, -0.30822, -0.9)
// in WoW axes, or the doodad's personal direction from its MOLT light or group.
uniform vec3 interior_sun_direction = vec3(-0.30822, -0.9, 0.30822);

varying vec3 world_position;
varying vec3 world_normal;
varying vec3 camera_position;
varying vec3 authored_color;
varying vec3 authored_specular;
varying vec2 projected_uv;
// GxBlend_BlendAdd writes colour already multiplied by the written alpha (see fragment()).
varying float premultiplied;

vec3 gamma_to_linear(vec3 gamma_color) {
	vec3 low = gamma_color / 12.92;
	vec3 high = pow((max(gamma_color, vec3(0.0)) + 0.055) / 1.055, vec3(2.4));
	return mix(high, low, lessThanEqual(gamma_color, vec3(0.04045)));
}

// posToTexCoord (commonFunctions.slang), from the view-space eye-to-vertex vector.
vec2 environment_coord(vec3 view_position, vec3 normal) {
	vec3 reflection = reflect(normalize(view_position), normalize(normal));
	vec3 lifted = vec3(reflection.x, reflection.y, reflection.z + 1.0);
	return -(normalize(lifted).xy * 0.5) + vec2(0.5);
}

// edgeScan (commonFunctions.slang).
float edge_scan(vec3 view_position, vec3 normal) {
	float facing = clamp(dot(-normalize(view_position), normal), 0.0, 1.0);
	return clamp(2.7 * facing * facing - 0.4, 0.0, 1.0);
}

vec2 transformed(mat3 matrix, vec2 uv) {
	return (matrix * vec3(uv, 1.0)).xy;
}

// BORDER returns transparent black outside [0, 1]; other axes wrap or clamp to edge.
vec4 sample_slot(sampler2D slot_texture, vec2 uv, int slot) {
	int address = (texture_address >> (slot * TEXTURE_ADDRESS_BITS_PER_SLOT)) & TEXTURE_ADDRESS_MASK;
	bool border = (address & TEXTURE_ADDRESS_BORDER) != 0;
	if (border && (any(lessThan(uv, vec2(0.0))) || any(greaterThan(uv, vec2(1.0))))) {
		return vec4(0.0);
	}
	int wrap = address & TEXTURE_ADDRESS_WRAP_MASK;
	if (wrap != 3) {
		vec2 half_texel = 0.5 / vec2(textureSize(slot_texture, 0));
		vec2 clamped = clamp(uv, half_texel, 1.0 - half_texel);
		uv = vec2((wrap & 1) != 0 ? uv.x : clamped.x, (wrap & 2) != 0 ? uv.y : clamped.y);
	}
	return texture(slot_texture, uv);
}

// makeFog2 with the batch's GX blend.
vec3 apply_retail_fog(vec3 color) {
	return retail_fog(color, world_position, camera_position, gx_blend);
}

// commonLightFunctions.slang applyAndMixAmbients, without precomputed light.
vec3 retail_ambient(vec3 sky, vec3 horizon, vec3 ground, vec3 normal, float n_dot_l) {
	float n_dot_up = dot(normal, vec3(0.0, 1.0, 0.0));
	vec3 hemisphere;
	if (n_dot_up >= 0.0) {
		hemisphere = mix(horizon, sky, n_dot_up);
	} else {
		hemisphere = mix(horizon, ground, -n_dot_up);
	}
	return mix(hemisphere * 0.7, hemisphere * 1.1, 0.5 + 0.5 * n_dot_l);
}

// The written colour, clamped like the reference's UNORM attachment. GxBlend_Mod2x blends
// DST_COLOR, SRC_COLOR: the destination times twice the colour, doubled in authored
// space so grey 0.5 stays neutral in the linear framebuffer.
vec3 blend_output(vec3 rgb) {
	rgb = clamp(rgb, vec3(0.0), vec3(1.0));
	return gamma_to_linear(gx_blend == 5 ? rgb * 2.0 : rgb);
}

void vertex() {
	if (tree_bend_enabled) {
		tree_bend(VERTEX, NORMAL, tree_pivot_0, tree_rotation_0, COLOR.r);
		tree_bend(VERTEX, NORMAL, tree_pivot_1, tree_rotation_1, COLOR.g);
	}
	world_position = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	projected_uv = vec2(
		dot(vec4(VERTEX, 1.0), projected_uv_row_1),
		dot(vec4(VERTEX, 1.0), projected_uv_row_2)
	);
}

// A 4x4 ordered-dither threshold in [0, 1) for the fragment at `pixel`.
float bayer4(vec2 pixel) {
	ivec2 cell = ivec2(mod(pixel, 4.0));
	int index = cell.x + cell.y * 4;
	const float matrix[16] = float[16](0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
	return (matrix[index] + 0.5) / 16.0;
}

void fragment() {
	// forEachVisibleMesh skips a batch while its opacity is ~0.
	if (transparency < 0.0001) {
		discard;
	}
	// A fading unit drops a dithered share of its shadow-map texels. Only the
	// directional shadow pass projects orthographically; the world camera is perspective.
	if (unit_shadow_fade && PROJECTION_MATRIX[3][3] == 1.0) {
		float distance_to_camera = distance(NODE_POSITION_WORLD, unit_shadow_camera);
		float share = clamp((unit_shadow_radius - distance_to_camera) / (0.1 * unit_shadow_radius), 0.0, 1.0);
		if (bayer4(FRAGCOORD.xy) >= share) {
			discard;
		}
	}
	// Godot flips the normal of back faces; the reference shades both sides with it.
	vec3 normal = normalize(FRONT_FACING ? NORMAL : -NORMAL);
	vec2 env = environment_coord(VERTEX, normal);
	vec2 t1 = transformed(texture_matrix_1, UV);
	vec2 t2 = transformed(texture_matrix_2, UV2);
	vec2 uv1 = t1;
	vec2 uv2 = vec2(0.0);
	vec2 uv3 = vec2(0.0);
	float edge_fade = 1.0;
	switch (vertex_shader) {
		case 1: uv1 = env; break; // Diffuse_Env
		case 2: uv2 = t2; break; // Diffuse_T1_T2
		case 3: uv2 = env; break; // Diffuse_T1_Env
		case 4: uv1 = env; uv2 = t1; break; // Diffuse_Env_T1
		case 5: uv1 = env; uv2 = env; break; // Diffuse_Env_Env
		case 6: uv2 = env; uv3 = t1; break; // Diffuse_T1_Env_T1
		case 7: uv2 = t1; break; // Diffuse_T1_T1
		case 8: uv2 = t1; uv3 = t1; break; // Diffuse_T1_T1_T1
		case 9: edge_fade = edge_scan(VERTEX, normal); break; // Diffuse_EdgeFade_T1
		case 10: uv1 = t2; break; // Diffuse_T2
		case 11: uv2 = env; uv3 = t2; break; // Diffuse_T1_Env_T2
		case 12: uv2 = t2; edge_fade = edge_scan(VERTEX, normal); break; // Diffuse_EdgeFade_T1_T2
		case 13: uv1 = env; edge_fade = edge_scan(VERTEX, normal); break; // Diffuse_EdgeFade_Env
		case 14: uv2 = t2; uv3 = t1; break; // Diffuse_T1_T2_T1
		case 15: uv2 = t2; break; // Diffuse_T1_T2_T3
		case 16: uv1 = t2; break; // Color_T1_T2_T3
		default: break; // Diffuse_T1, BW_Diffuse_T1(_T2)
	}
	if (projected_ground_batch) {
		// The section map supplies the base coordinate; only slots 0 and 1 use texture transforms.
		uv1 = transformed(texture_matrix_1, projected_uv);
		uv2 = transformed(texture_matrix_2, projected_uv);
		uv3 = projected_uv;
	}
	vec4 mesh = vec4(mesh_color, transparency) * edge_fade;
	vec3 w = texture_weights;
	// Shaders 26 and 28 sample their crossfade layers at the first coordinate.
	bool crossfade = pixel_shader == 26 || pixel_shader == 28;
	vec4 tex = sample_slot(base_texture, uv1, 0);
	vec4 tex2 = sample_slot(second_texture, crossfade ? uv1 : uv2, 1);
	vec4 tex3 = sample_slot(third_texture, crossfade ? uv1 : uv3, 2);
	vec3 diffuse = mesh.rgb * tex.rgb;
	vec3 specular = vec3(0.0);
	float discard_alpha = 1.0;
	bool can_discard = false;
	int resolved_pixel_shader = projected_ground_batch ? PROJECTED_THREE_TEXTURE_PIXEL_SHADER : pixel_shader;
	switch (resolved_pixel_shader) {
		case 1: discard_alpha = tex.a; can_discard = true; break; // Combiners_Mod
		case 2: diffuse *= tex2.rgb; discard_alpha = tex2.a; can_discard = true; break; // Opaque_Mod
		case 3: diffuse *= tex2.rgb * 2.0; discard_alpha = tex2.a * 2.0; can_discard = true; break; // Opaque_Mod2x
		case 4: diffuse *= tex2.rgb * 2.0; break; // Opaque_Mod2xNA
		case 5: diffuse *= tex2.rgb; break; // Opaque_Opaque
		case 6: diffuse *= tex2.rgb; discard_alpha = tex.a * tex2.a; can_discard = true; break; // Mod_Mod
		case 7: diffuse *= tex2.rgb * 2.0; discard_alpha = tex.a * tex2.a * 2.0; can_discard = true; break; // Mod_Mod2x
		case 8: { // Mod_Add: a third slot masks the whole stage, coverage and additive layer.
			float mask = texture_count > 2 ? sample_slot(third_texture, UV, 2).a : 1.0;
			discard_alpha = (tex.a + tex2.a) * mask;
			can_discard = true;
			specular = tex2.rgb * mask;
			break;
		}
		case 9: diffuse *= tex2.rgb * 2.0; discard_alpha = tex.a; can_discard = true; break; // Mod_Mod2xNA
		case 10: discard_alpha = tex.a; can_discard = true; specular = tex2.rgb; break; // Mod_AddNA
		case 11: diffuse *= tex2.rgb; discard_alpha = tex.a; can_discard = true; break; // Mod_Opaque
		case 12: diffuse = mesh.rgb * mix(tex.rgb * tex2.rgb * 2.0, tex.rgb, tex.a); break; // Opaque_Mod2xNA_Alpha
		case 13: specular = tex2.rgb * tex2.a; break; // Opaque_AddAlpha
		case 14: specular = tex2.rgb * tex2.a * (1.0 - tex.a); break; // Opaque_AddAlpha_Alpha
		case 15: // Opaque_Mod2xNA_Alpha_Add
			diffuse = mesh.rgb * mix(tex.rgb * tex2.rgb * 2.0, tex.rgb, tex.a);
			specular = tex3.rgb * tex3.a * w.b;
			break;
		case 16: discard_alpha = tex.a; can_discard = true; specular = tex2.rgb * tex2.a; break; // Mod_AddAlpha
		case 17: // Mod_AddAlpha_Alpha
			discard_alpha = tex.a + tex2.a * (0.3 * tex2.r + 0.59 * tex2.g + 0.11 * tex2.b);
			can_discard = true;
			specular = tex2.rgb * tex2.a * (1.0 - tex.a);
			break;
		case 18: diffuse = mesh.rgb * mix(mix(tex.rgb, tex2.rgb, tex2.a), tex.rgb, tex.a); break; // Opaque_Alpha_Alpha
		case 19: diffuse = mesh.rgb * mix(tex.rgb * tex2.rgb * 2.0, tex3.rgb, tex3.a); break; // Opaque_Mod2xNA_Alpha_3s
		case 20: specular = tex2.rgb * tex2.a * w.g; break; // Opaque_AddAlpha_Wgt
		case 21: discard_alpha = tex.a + tex2.a; can_discard = true; specular = tex2.rgb * (1.0 - tex.a); break; // Mod_Add_Alpha
		case 22: diffuse = mesh.rgb * mix(tex.rgb * tex2.rgb, tex.rgb, tex.a); break; // Opaque_ModNA_Alpha
		case 23: discard_alpha = tex.a; can_discard = true; specular = tex2.rgb * tex2.a * w.g; break; // Mod_AddAlpha_Wgt
		case 24: diffuse = mesh.rgb * mix(tex.rgb, tex2.rgb, tex2.a); specular = tex.rgb * tex.a * w.r; break; // Opaque_Mod_Add_Wgt
		case 25: { // Opaque_Mod2xNA_Alpha_UnshAlpha
			float glow = clamp(tex3.a * w.b, 0.0, 1.0);
			diffuse = mesh.rgb * mix(tex.rgb * tex2.rgb * 2.0, tex.rgb, tex.a) * (1.0 - glow);
			specular = tex3.rgb * glow;
			break;
		}
		case 26: { // Mod_Dual_Crossfade
			vec4 layered = mix(mix(tex, tex2, clamp(w.g, 0.0, 1.0)), tex3, clamp(w.b, 0.0, 1.0));
			diffuse = mesh.rgb * layered.rgb;
			discard_alpha = layered.a;
			can_discard = true;
			break;
		}
		case 28: { // Mod_Masked_Dual_Crossfade: its mask samples the second coordinate.
			vec4 layered = mix(mix(tex, tex2, clamp(w.g, 0.0, 1.0)), tex3, clamp(w.b, 0.0, 1.0));
			diffuse = mesh.rgb * layered.rgb;
			discard_alpha = layered.a * sample_slot(fourth_texture, uv2, 3).a;
			can_discard = true;
			break;
		}
		case 27: diffuse = mesh.rgb * mix(mix(tex.rgb * tex2.rgb * 2.0, tex3.rgb, tex3.a), tex.rgb, tex.a); break; // Opaque_Mod2xNA_Alpha_Alpha
		case 29: diffuse = mesh.rgb * mix(tex.rgb, tex2.rgb, tex2.a); break; // Opaque_Alpha
		// Guild shaders with the reference's unit generic parameters.
		case 30: diffuse = mesh.rgb * mix(tex.rgb * mix(vec3(1.0), tex2.rgb, tex2.a), tex3.rgb, tex3.a); discard_alpha = tex.a; can_discard = true; break;
		case 31: diffuse = mesh.rgb * tex.rgb * mix(vec3(1.0), tex2.rgb, tex2.a); discard_alpha = tex.a; can_discard = true; break;
		case 32: diffuse = mesh.rgb * mix(tex.rgb * mix(vec3(1.0), tex2.rgb, tex2.a), tex3.rgb, tex3.a); break;
		case 33: discard_alpha = tex.a; can_discard = true; break; // Mod_Depth
		case 34: diffuse = vec3(0.0); discard_alpha = tex.a; can_discard = true; break; // Illum
		case 35: { // Mod_Mod_Mod_Const
			vec4 product = tex * tex2 * tex3;
			diffuse = mesh.rgb * product.rgb;
			discard_alpha = product.a;
			can_discard = true;
			break;
		}
		case 36: diffuse *= tex2.rgb; discard_alpha = tex.a * tex2.a; can_discard = true; break; // Mod_Mod_Depth
		case PROJECTED_THREE_TEXTURE_PIXEL_SHADER: { // Projected_Unlit_Three_Texture
			// AT-DRAW-4: Consecration batch 0 selects bundle 2977230 entry 2 on the
			// feature-level-11+ route; that program has no discard. AT-DRAW-5 §3 decodes entry 2
			// for material mode 4 (blend 7) and lighting mode 0:
			//   S = 4 T0 T1 T2, X = |2 S.rgb C.rgb| + E, A0 = S.a C.a, Q = h (X, A0).
			// AT-DRAW-6 §2: the projected receiver draw replaces the unlit zero vertex colour with
			// B + D packed to bytes (each channel clamped to 0..1, times 255, converted to an
			// integer) and expanded by 1/255, alpha 255; the vertex program halves the RGB. D is
			// object RGB (1) times the colour track, mesh_color here; this port has no object
			// tint, so B = 0. The integer conversion truncates, like a C cast; the doc does not
			// name the rounding mode. AT-DRAW-6 §3: the frame-effect term E comes from weather
			// lightning and is zero with no active strike; this port models no lightning, so
			// E = 0. With k = 1, Q.a = h A0 (1 - d + d^2); t = 0 gives d = 1. Desaturation s and
			// projected-Z fz are taken as 0 and 1, the receiver query scalar as 1.
			vec4 s = 4.0 * tex * tex2 * tex3;
			vec3 receiver_color = floor(clamp(mesh_color, 0.0, 1.0) * 255.0) / 255.0;
			vec3 vertex_rgb = 0.5 * receiver_color;
			diffuse = abs(2.0 * s.rgb * vertex_rgb);
			discard_alpha = s.a;
			can_discard = false;
			break;
		}
		default: break; // Combiners_Opaque
	}
	float alpha_cutoff = 0.501960814;
	bool alpha_test_batch = gx_blend == 1;
	if (can_discard && alpha_test_batch && discard_alpha < alpha_cutoff) {
		discard;
	}
	// The reference's UNORM colour attachment clamps the written alpha and colour.
	vec4 color = vec4(diffuse, clamp(gx_blend <= 1 ? mesh.a : discard_alpha * mesh.a, 0.0, 1.0));
	// Keep authored lighting, but do not compile out Godot's SSAO sampling.
	IRRADIANCE = vec4(0.0, 0.0, 0.0, 1.0);
	RADIANCE = vec4(0.0, 0.0, 0.0, 1.0);
	ALBEDO = vec3(1.0);
	ROUGHNESS = 1.0;
	// ALPHA starts at the instance's fade, 1 - GeometryInstance3D.transparency: the retail
	// scenery distance fade of a placement, without a per-placement material write.
	// GxBlend_BlendAdd (13) blends ONE / ONE_MINUS_SRC_ALPHA, like the ribbon shader: without
	// premultiplying here a texel whose alpha is 0 still adds its full colour, which fills a
	// billboard's soft corners and draws a hard-edged square. A projected ground batch
	// premultiplies by its draw alpha h only, never by the texture product (AT-DRAW-2 §4).
	// The opaque variants replace the ALPHA lines: any ALPHA reference moves a material into
	// Godot's transparent pass.
	float premultiply_alpha = projected_ground_batch ? mesh.a : color.a;
	premultiplied = gx_blend == 13 ? ALPHA * premultiply_alpha : 1.0;
	ALPHA *= color.a;
	authored_color = color.rgb;
	authored_specular = specular * mesh.rgb;
	camera_position = CAMERA_POSITION_WORLD;
	if ((render_flags & 1) != 0) {
		vec3 rgb = color.rgb + authored_specular;
		// Material mode 4 scales all of Q by the region attenuation and adds no fog colour
		// (AT-DRAW-5 §4); the neutral region record's attenuation is 1.
		if ((render_flags & 2) == 0 && !projected_ground_batch) {
			rgb = apply_retail_fog(rgb);
		}
		EMISSION = blend_output(rgb) * premultiplied;
	}
	// INFERRED local ShadowyEffect rendering: a view-facing emissive rim, not Retail post-processing.
	if (shadowy_strength > 0.0) {
		float rim = 1.0 - clamp(dot(normal, normalize(VIEW)), 0.0, 1.0);
		vec3 primary = gamma_to_linear(shadowy_primary_color) * shadowy_inner_strength;
		vec3 secondary = gamma_to_linear(shadowy_secondary_color) * shadowy_outer_strength;
		EMISSION += mix(primary, secondary, rim) * rim * shadowy_strength * ALPHA;
	}
	world_normal = normalize((INV_VIEW_MATRIX * vec4(normal, 0.0)).xyz);
}

void light() {
	if (LIGHT_IS_DIRECTIONAL && (render_flags & 1) == 0) {
		vec3 normal = normalize(world_normal);
		float n_dot_l = clamp(dot(normal, -normalize(light_sun_direction())), 0.0, 1.0);
		vec3 light_color = retail_ambient(light_ambient(), light_horizon_ambient(), light_ground_ambient(), normal, n_dot_l) + light_direct() * n_dot_l * ATTENUATION;
		if (exterior_blend < 1.0) {
			float interior_dot = clamp(dot(normal, -normalize(interior_sun_direction)), 0.0, 1.0);
			vec3 interior = retail_ambient(interior_ambient, interior_horizon_ambient, interior_ground_ambient, normal, interior_dot) + interior_direct * interior_dot;
			light_color = mix(interior, light_color, exterior_blend);
		}
		// calcLight: (matDiffuse * light) + specular.
		vec3 rgb = authored_color * light_color + authored_specular;
		if ((render_flags & 2) == 0) {
			rgb = apply_retail_fog(rgb);
		}
		DIFFUSE_LIGHT += blend_output(rgb) * premultiplied;
	} else if (!LIGHT_IS_DIRECTIONAL && (render_flags & 1) == 0 && gx_blend <= 1) {
		// M2 point lights reach opaque surfaces only: WebWowViewerCpp applies them in
		// its deferred pass (pointLight.frag.slang:43-58). LIGHT_COLOR carries Godot's PI.
		float n_dot_l = max(dot(NORMAL, LIGHT), 0.0);
		DIFFUSE_LIGHT += gamma_to_linear(authored_color) * LIGHT_COLOR / PI * m2_point_light_attenuation(ATTENUATION, SPECULAR_AMOUNT) * n_dot_l;
	}
}
