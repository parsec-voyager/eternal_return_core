extends Node
## The depth buffer's precision with a near clip plane (main.gd --test=res://tests/xr_depth.gd; in the headset via
## user://launch_args: no one need wear it): pairs of quads, a red one in front of a blue one, DISTANCES away (drone
## meters, the far plane at FAR) and GAPS apart (a share of their distance), drawn offscreen on the device's own GPU
## with the near plane at each of NEARS; each pair's pixels read back. Blue showing through: the depth buffer can't
## tell them apart there (surfaces that near each other flicker in flight). Prints, for each near plane and distance,
## the smallest gap it tells apart, then XR DEPTH DONE.

const NEARS := [0.5, 0.1]
const FAR := 50000.0
const DISTANCES := [10.0, 100.0, 1000.0, 10000.0, 30000.0, 45000.0]
const GAPS := [0.000001, 0.000003, 0.00001, 0.00003, 0.0001, 0.001, 0.01]
const SIZE := Vector2i(1200, 720)
const SHADER := """shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
uniform vec3 color : source_color;
void fragment() {
	ALBEDO = color;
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


func flat(color: Color) -> ShaderMaterial:
	var material := ShaderMaterial.new()
	material.shader = Shader.new()
	material.shader.code = SHADER
	material.set_shader_parameter("color", color)
	return material


func run() -> void:
	await wait(3.0)
	var view := SubViewport.new()
	view.size = SIZE
	view.own_world_3d = true
	view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	add_child(view)
	var camera := Camera3D.new()
	camera.fov = 90.0
	camera.far = FAR
	view.add_child(camera)
	camera.make_current()
	var red := flat(Color.RED)
	var blue := flat(Color.BLUE)
	# Each pair at its own spot in the view: distances across, gaps down
	var cells := []
	for i in range(DISTANCES.size()):
		for j in range(GAPS.size()):
			var across := deg_to_rad(-38.0 + 76.0 * (i + 0.5) / DISTANCES.size())
			var down := deg_to_rad(28.0 - 56.0 * (j + 0.5) / GAPS.size())
			var ahead := Vector3(sin(across) * cos(down), sin(down), -cos(across) * cos(down))
			var d: float = DISTANCES[i]
			for k in range(2):
				var quad := MeshInstance3D.new()
				var mesh := QuadMesh.new()
				mesh.size = Vector2.ONE * d * tan(deg_to_rad(5.0)) * (1.0 if k == 0 else 1.6)
				quad.mesh = mesh
				quad.material_override = red if k == 0 else blue
				view.add_child(quad)
				var at: Vector3 = ahead * d * (1.0 + (float(GAPS[j]) if k == 1 else 0.0))
				quad.transform = Transform3D(Basis.looking_at(ahead, Vector3.UP), at)
			cells.append([i, j, ahead * d])
	for near in NEARS:
		camera.near = near
		await wait(0.5)
		var image := view.get_texture().get_image()
		image.convert(Image.FORMAT_RGB8)
		var smallest := []
		for i in range(DISTANCES.size()):
			var told := INF
			for cell in cells:
				if cell[0] != i:
					continue
				var middle := camera.unproject_position(cell[2])
				var blue_px := 0
				for dy in range(-4, 5):
					for dx in range(-4, 5):
						var c := image.get_pixel(int(middle.x) + dx, int(middle.y) + dy)
						if c.b8 > c.r8:
							blue_px += 1
				if blue_px == 0:
					told = minf(told, GAPS[cell[1]])
			smallest.append("%s m: %s" % [str(DISTANCES[i]), ("%.4f%%" % (told * 100.0)) if told < INF else "none of the gaps"])
		print("XR DEPTH near %s: smallest gap told apart at %s" % [near, ", ".join(smallest)])
	print("XR DEPTH DONE")
