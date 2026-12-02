extends Node
## The materials' fog on far things, on the device's own GPU (main.gd --test=res://tests/xr_far.gd; in the headset via
## user://launch_args, no one need wear it): red squares DRONE_METERS away (at the map's drone scale, in world units as
## the map draws them) drawn by a camera of its own into an offscreen viewport with the materials' fog
## (fog.gdshaderinc), the pixels read back and each square's middle checked against the fog worked out here: its red
## light left plus the sky's light built up (black or far off: the fog's math gone wrong on this GPU, as the Quest's
## black specks on fogged arches). Prints each square, then XR FAR PASS or FAIL.

const DRONE_METERS := [500.0, 2000.0, 6000.0, 8000.0, 9000.0, 12000.0, 20000.0, 35000.0, 49000.0]
## Off by more than this (8-bit, any channel) from the fog worked out here: wrong
const TOLERANCE := 6
const SIZE := Vector2i(1152, 128)
const SHADER := """shader_type spatial;
render_mode unshaded, cull_disabled;
#include "res://fog.gdshaderinc"
void fragment() {
	ErMaterialFog fog = er_material_fog(VERTEX, INV_VIEW_MATRIX);
	ALBEDO = vec3(1.0, 0.0, 0.0) * fog.tint;
	FOG = fog.fog;
}
"""

var main


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


## fog.gdshaderinc's er_sky_light(), here: the sky's light the way eye looks (the disc left out: no square is on it)
## (The map's sky, as main.gd sets the fog's global uniforms from it: those can't be read back outside the editor)
func sky_light(eye: Vector3) -> Vector3:
	var sky: Dictionary = main.map.sky()
	var fog_color: Color = sky["color"]
	var color := Vector3(fog_color.r, fog_color.g, fog_color.b)
	var sun: Vector3 = sky.get("sun_direction", Vector3.ZERO)
	if sun.length() > 0.0:
		var f := eye.normalized().dot(sun.normalized())
		var strength: Vector3 = sky.get("glow_strength", Vector3.ZERO)
		var width: Vector3 = sky.get("glow_width", Vector3.ONE)
		var sun_rgb: Color = sky.get("sun_color", Color.WHITE)
		var sun_color := Vector3(sun_rgb.r, sun_rgb.g, sun_rgb.b)
		var glow := strength.x * exp((f - 1.0) / width.x) + strength.y * exp((f - 1.0) / width.y) + strength.z * exp((f - 1.0) / width.z)
		color += glow * sun_color
	return color


func run() -> void:
	await wait(4.0)
	# In drawn units (the headset draws the map at main.render_scale: a drone meter a unit)
	var size: float = main.map.drone_scale() * main.render_scale
	var distance: float = main.map.fog_distance() * main.fog_scale * main.render_scale
	var extinction: Vector3 = main.map.sky()["fog_extinction"]
	var airlight: Vector3 = main.map.sky()["fog_airlight"]
	# The materials' fog on, as in the headset, for the run
	RenderingServer.global_shader_parameter_set("er_fog_in_materials", true)
	var view := SubViewport.new()
	view.size = SIZE
	view.own_world_3d = true
	view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	add_child(view)
	var camera := Camera3D.new()
	camera.fov = 90.0
	camera.near = DRONE_METERS[0] * size * 0.1
	camera.far = DRONE_METERS[-1] * size * 1.5
	view.add_child(camera)
	camera.make_current()
	var material := ShaderMaterial.new()
	material.shader = Shader.new()
	material.shader.code = SHADER
	var squares := []
	for i in range(DRONE_METERS.size()):
		var d: float = DRONE_METERS[i] * size
		# Across the view's width, each square as wide as its share of it
		var across := deg_to_rad(-40.0 + 80.0 * (i + 0.5) / DRONE_METERS.size())
		var ahead := Vector3(sin(across), 0.0, -cos(across))
		var quad := MeshInstance3D.new()
		var mesh := QuadMesh.new()
		mesh.size = Vector2.ONE * d * tan(deg_to_rad(6.0))
		quad.mesh = mesh
		quad.material_override = material
		view.add_child(quad)
		quad.transform = Transform3D(Basis.looking_at(ahead, Vector3.UP), ahead * d)
		squares.append([d, ahead])
	await wait(1.0)
	var image := view.get_texture().get_image()
	image.convert(Image.FORMAT_RGB8)
	var failed := 0
	for i in range(squares.size()):
		var d: float = squares[i][0]
		var ahead: Vector3 = squares[i][1]
		var at := camera.unproject_position(ahead * d)
		var got := image.get_pixelv(Vector2i(at))
		# The fog worked out here: each channel's light left (red's only: the square is red) plus the air built up
		var left := Vector3(exp(-d / (extinction.x * distance)), exp(-d / (extinction.y * distance)), exp(-d / (extinction.z * distance)))
		var built := Vector3.ONE - Vector3(exp(-d / (airlight.x * distance)), exp(-d / (airlight.y * distance)), exp(-d / (airlight.z * distance)))
		var air := sky_light(ahead) * built
		var want := Color(left.x + air.x, air.y, air.z).linear_to_srgb()
		var off := maxi(absi(got.r8 - want.r8), maxi(absi(got.g8 - want.g8), absi(got.b8 - want.b8)))
		var bad := off > TOLERANCE
		failed += int(bad)
		print("XR FAR square %d: %.0f drone m (%.0f world units): got (%d,%d,%d), the fog says (%d,%d,%d)%s" % [i, DRONE_METERS[i], d, got.r8, got.g8, got.b8, want.r8, want.g8, want.b8, "  WRONG" if bad else ""])
	RenderingServer.global_shader_parameter_set("er_fog_in_materials", main.xr != null or main.headset_fog_shown)
	print("XR FAR %s: %d of %d squares wrong" % ["PASS" if failed == 0 else "FAIL", failed, squares.size()])
