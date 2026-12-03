extends Node
## The floor levels' ordering seen by two eyes (main.gd --test=res://tests/xr_stereo.gd via user://launch_args, the
## headset worn or held awake): two pairs of quads a meter in front of the head, each a small quad with a bigger one
## behind it at the same place, in the levels' own shader (taken from a level of the map, which is then hidden):
## - left, the levels' way now: the big one pushed back by the shader (push PUSHED: in depth alone, at each eye);
## - right, the way it was: the big one scaled in the scene about the camera's point by 1 + PUSHED.
## "XR SHOT stereo_pairs": in the picture's two eyes, the small quad sits the same way on the big one in both for the
## left pair; for the right pair it's shifted between the eyes (the levels standing at different depths). Read by
## tools/stereo_pairs.gd from the whole picture (tools/quest_test.sh's stereo_pairs.full.png; the quads' colors:
## magenta on green, red on yellow). Then XR STEREO DONE.
## In the headset, 2026-12-03: the shader's pair 3 px apart between the eyes (the HUD's text over its corners), the
## scaled pair 20 px (17 by the geometry: quads at 1 m and 1.3 m, the eyes 63 mm apart).

const PUSHED := 0.3
const AWAY := 1.0
const SMALL := 0.16
const BIG := 0.3

var main


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


## The levels' shader: a mesh under the map whose material has a push
func level_shader() -> Shader:
	var stack: Array = [main.map]
	while not stack.is_empty():
		var node: Node = stack.pop_back()
		stack.append_array(node.get_children())
		if node is MeshInstance3D and node.material_override is ShaderMaterial:
			var shader: Shader = node.material_override.shader
			if shader != null and shader.code.contains("uniform float push"):
				return shader
	return null


func quad(shader: Shader, color: Color, size: float, push: float, at: Transform3D) -> void:
	var instance := MeshInstance3D.new()
	var mesh := QuadMesh.new()
	mesh.size = Vector2.ONE * size
	instance.mesh = mesh
	var material := ShaderMaterial.new()
	material.shader = shader
	material.set_shader_parameter("shown", 0.0)
	material.set_shader_parameter("floor_color", color)
	material.set_shader_parameter("push", push)
	instance.material_override = material
	main.add_child(instance)
	instance.global_transform = at


func run() -> void:
	await wait(6.0)
	var shader := level_shader()
	if shader == null:
		print("XR STEREO FAIL: no level with a push in its material")
		return
	main.map.visible = false
	var head: Transform3D = main.xr.head.global_transform
	var eye: Vector3 = main.camera.global_transform.origin
	var facing := Basis.looking_at(-head.basis.z, Vector3.UP)
	for pair in [[-0.28, Color(1.0, 0.0, 1.0), Color(0.0, 1.0, 0.0), true], [0.28, Color(1.0, 0.0, 0.0), Color(1.0, 1.0, 0.0), false]]:
		var at: Vector3 = head.origin - head.basis.z * AWAY + head.basis.x * pair[0] + head.basis.y * 0.22
		quad(shader, pair[1], SMALL, 0.0, Transform3D(facing, at))
		if pair[3]:
			quad(shader, pair[2], BIG, PUSHED, Transform3D(facing, at))
		else:
			quad(shader, pair[2], BIG, 0.0, Transform3D(facing.scaled(Vector3.ONE * (1.0 + PUSHED)), eye + (at - eye) * (1.0 + PUSHED)))
	print("XR STEREO head %s from the camera's point (room m)" % ((head.origin - eye) / main.render_scale))
	await wait(2.0)
	print("XR SHOT stereo_pairs")
	await wait(6.0)
	print("XR STEREO DONE")
