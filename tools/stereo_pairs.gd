extends SceneTree
## Reads tests/xr_stereo.gd's picture (godot --headless --script tools/stereo_pairs.gd, PICTURE=<the headset's whole
## picture: its two eyes side by side, `adb exec-out screencap -p`>): in each eye, where each pair's small quad sits on
## its big one, and how far that differs between the eyes: 0 for levels at one depth. A quad's middle is where its
## diagonals cross, from its four corners (its topmost, rightmost, lowest and leftmost pixels): the Quest's eyes'
## pictures are turned against each other (its displays are canted), so the quads stand as diamonds, and seen at an
## angle a box round one has its middle elsewhere.
func _init() -> void:
	var image := Image.load_from_file(OS.get_environment("PICTURE"))
	image.convert(Image.FORMAT_RGB8)
	var half := image.get_width() / 2
	var names := ["magenta", "green", "red", "yellow"]
	# Each color's corners in each eye: top, right, bottom, left
	var corners := {}
	for y in range(image.get_height()):
		for x in range(image.get_width()):
			var c := image.get_pixel(x, y)
			var top := maxf(c.r, maxf(c.g, c.b))
			if top < 0.25:
				continue
			var r := c.r / top
			var g := c.g / top
			var b := c.b / top
			var which := -1
			if r > 0.8 and b > 0.8 and g < 0.45:
				which = 0
			elif g > 0.8 and r < 0.45 and b < 0.45:
				which = 1
			elif r > 0.8 and g < 0.45 and b < 0.45:
				which = 2
			elif r > 0.8 and g > 0.8 and b < 0.45:
				which = 3
			if which < 0:
				continue
			var key := Vector2i(which, 0 if x < half else 1)
			var at := Vector2(x, y)
			if not corners.has(key):
				corners[key] = [at, at, at, at]
			var four: Array = corners[key]
			if y < four[0].y:
				four[0] = at
			if x > four[1].x:
				four[1] = at
			if y > four[2].y:
				four[2] = at
			if x < four[3].x:
				four[3] = at
	for pair in [["the shader's push (now)", 0, 1], ["scaled about the camera's point (before)", 2, 3]]:
		var apart := []
		for eye in range(2):
			var small = middle(corners.get(Vector2i(pair[1], eye)))
			var big = middle(corners.get(Vector2i(pair[2], eye)))
			apart.append(null if small == null or big == null else small - big)
		if apart[0] == null or apart[1] == null:
			print("STEREO %s: a quad not found in an eye (%s on %s)" % [pair[0], names[pair[1]], names[pair[2]]])
		else:
			print("STEREO %s: %s sits (%.1f, %.1f) px off %s's middle in the left eye, (%.1f, %.1f) px in the right: %.1f px apart between the eyes" % [
				pair[0], names[pair[1]], apart[0].x, apart[0].y, names[pair[2]], apart[1].x, apart[1].y, (apart[0] - apart[1]).length()])
	quit()


## Where a quad's diagonals cross (its corners: top, right, bottom, left)
func middle(four):
	if four == null:
		return null
	return Geometry2D.line_intersects_line(four[0], four[2] - four[0], four[3], four[1] - four[3])
