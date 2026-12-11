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
