extends Node
## Black specks where fogged things should be the sky (the left Y in the headset, xr.gd; or --test= via
## user://launch_args): the same view as it is, then with one part of the lighting off at a time (the sky's reflections,
## specular, Burley's diffuse for Lambert's, ambient light, all of it), "XR SHOT specks_<name>" at each for the headset's
## picture (2026-12-02: the specks went unlit; the fog's values and the normals weren't NaN).

var main
var originals := {}


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func wait(seconds: float) -> void:
	var until := Time.get_ticks_msec() + seconds * 1000.0
	while Time.get_ticks_msec() < until:
		await get_tree().process_frame


func shaders() -> Array:
	var found := {}
	var stack: Array = [main.map]
	while not stack.is_empty():
		var node: Node = stack.pop_back()
		stack.append_array(node.get_children())
		if node is GeometryInstance3D and node.material_override is ShaderMaterial:
			found[node.material_override.shader] = true
	return found.keys()


func shot(name: String) -> void:
	await wait(3.0)
	print("XR SHOT specks_%s" % name)
	await wait(2.0)


## Every map shader's render_mode with more added (all of them back as they were first, if more is empty; a mode
## already there, as the headset's specular_disabled (lib.rs material_code()), left as it is)
func shade(more: String) -> void:
	for shader in originals:
		var code: String = originals[shader]
		if more != "" and not code.contains(more):
			code = code.replace("render_mode ", "render_mode " + more + ", ")
		shader.code = code


func run() -> void:
	for shader in shaders():
		originals[shader] = shader.code
	var environment: Environment = main.environment
	var reflected := environment.reflected_light_source
	await shot("as_is")
	environment.reflected_light_source = Environment.REFLECTION_SOURCE_DISABLED
	await shot("no_sky_reflections")
	environment.reflected_light_source = reflected
	shade("specular_disabled")
	await shot("specular_off")
	shade("diffuse_lambert")
	await shot("lambert")
	shade("ambient_light_disabled")
	await shot("no_ambient")
	shade("unshaded")
	await shot("unlit")
	shade("")
	print("XR SPECKS DONE")
	queue_free()
