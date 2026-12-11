// A surface's light as the add-on's Rendered viewport has it (its tools/fog_look.py: the materials are emission, no
// lamp lights them): its color times Blender's basic_bright MatCap, looked up by the normal in the camera's space as
// Solid mode does, times the sun's term 1 - k + 4 k f, f how squarely the surface faces the sun (0 facing away) in the
// sun's color and k the scene's sun_light (0.5 unless the scene says; no sun: the MatCap alone). f averages 1 / 4
// over every direction, so surfaces facing every way keep the MatCap's own brightness on average. Colors linear, as
// Blender's. A material using it is unshaded (Godot's own sun and ambient light aren't in it).
//
// The camera whose space the MatCap is looked up in is main.gd's to say (er_look_view, the world's turn into it): the
// camera the picture is drawn from on a screen, as in Blender; in the headset the drone's own camera, not the head's,
// so the light turns with the drone as it does in Blender and never with the head.

global uniform sampler2D er_matcap : filter_linear, repeat_disable;
global uniform mat3 er_look_view;
global uniform float er_sun_light;
// (fog.gdshaderinc's, declared again where a material has no fog of its own: the sky's sun is the one that lights)
#ifndef ER_SUN_DECLARED
global uniform vec3 er_sun_direction;
global uniform vec3 er_sun_color;
#endif

// color lit so, on a surface whose normal is normal_view in the eye's space (the eye's world turn: inv_view)
vec3 er_look(vec3 color, vec3 normal_view, mat4 inv_view) {
	vec3 er_n = normalize(mat3(inv_view) * normal_view);
	vec3 er_c = er_look_view * er_n;
	// (the image's rows from its top here, from its bottom in Blender)
	vec3 er_lit = color * texture(er_matcap, vec2(0.5 + 0.5 * er_c.x, 0.5 - 0.5 * er_c.y)).rgb;
	if (length(er_sun_direction) > 0.0) {
		float er_f = max(dot(er_n, normalize(er_sun_direction)), 0.0);
		er_lit *= 1.0 - er_sun_light + 4.0 * er_sun_light * er_f * er_sun_color;
	}
	return er_lit;
}

// color lit by another MatCap than the Rendered look's, as Blender's Solid view lights it with a MatCap (a scene map's
// look, its file's own view: the color times the MatCap's diffuse layer plus its specular one, specular 0 or 1 as the
// view's Specular Highlights is), then the sun's term where the scene has a sun. Looked up as Solid mode does
// (Workbench's matcap_uv_compute()): by the normal in a frame about the line of sight to the point (at, in the eye's
// space), not the camera's own axes, so a face keeps its light toward the edges of a wide view; and 0.496 of the
// way out, a texel in from the image's rim.
vec3 er_look_with(vec3 color, vec3 normal_view, vec3 at, mat4 inv_view, sampler2D diffuse, sampler2D shine, float specular) {
	vec3 er_n = normalize(mat3(inv_view) * normal_view);
	vec3 er_c = er_look_view * er_n;
	vec3 er_i = er_look_view * normalize(mat3(inv_view) * -at);
	float er_a = 1.0 / (1.0 + er_i.z);
	float er_b = -er_i.x * er_i.y * er_a;
	vec2 er_m = vec2(dot(vec3(1.0 - er_i.x * er_i.x * er_a, er_b, -er_i.x), er_c), dot(vec3(er_b, 1.0 - er_i.y * er_i.y * er_a, -er_i.y), er_c));
	vec2 er_uv = vec2(0.5 + 0.496 * er_m.x, 0.5 - 0.496 * er_m.y);
	vec3 er_lit = color * texture(diffuse, er_uv).rgb + specular * texture(shine, er_uv).rgb;
	if (length(er_sun_direction) > 0.0) {
		float er_f = max(dot(er_n, normalize(er_sun_direction)), 0.0);
		er_lit *= 1.0 - er_sun_light + 4.0 * er_sun_light * er_f * er_sun_color;
	}
	return er_lit;
}
