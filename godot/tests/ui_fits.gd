extends Node
## The panel's pages fit the panel (main.gd --map=<any> --test=res://tests/ui_fits.gd --profile=<a test's own> [--out=
## <folder>], in a window): each page shown in turn, its least width against the room the panel gives a page (the
## panel's width less the list's and the margins, the same on the screen and in the headset). A page wider than that
## grows past the panel's edge and what's at its rows' right ends is cut off (11 December 2026, the user's headset
## screenshot: the title, a controller's Forget and Assign buttons; a number's slider, 150 px at least, had made three
## pages' rows up to 448 px for 392). Each row too wide is named with its parts' least widths. FITS PASS if none is.
## A pretend controller of a long name is connected (ui.gd's test_device), so the Controller page has its rows.
## With --out, each page's picture (page_<n>.png).

const Args := preload("res://args.gd")

var main: Node


func _ready() -> void:
	main = get_parent()
	run.call_deferred()


func widest(node: Node, room: float, out: Array) -> void:
	for child in node.get_children():
		if child is Control and child.visible:
			var least: float = child.get_combined_minimum_size().x
			if least > room and (child is HBoxContainer or child.get_child_count() == 0):
				var words := []
				for c in child.get_children():
					if c is Label or c is Button:
						words.append(str(c.text).left(28))
					else:
						words.append("%s:%d" % [c.get_class(), int(c.get_combined_minimum_size().x)])
				out.append("%d px (%s): %s" % [int(least), child.get_class(), " | ".join(words)])
			widest(child, room, out)


func run() -> void:
	var ui = main.ui
	var out_folder := ""
	for argument in Args.user():
		if argument.begins_with("--out="):
			out_folder = argument.trim_prefix("--out=")
	for i in range(30):
		await get_tree().process_frame
	# (a pretend controller with a long name, the user's radio's: its rows on the Controller page, with their Forget
	# and Assign buttons at the right end)
	ui.test_device = "EdgeTX Radiomaster Pocket Joystick"
	ui.set_open(true)
	for i in range(10):
		await get_tree().process_frame
	var failures := 0
	for k in range(ui.pages.size()):
		ui.go_to_tab(k, false, false)
		for i in range(6):
			await get_tree().process_frame
		var page: Control = ui.pages[k]
		# (the room a page has: the scroll's width where no page has stretched it, the panel's less the list's)
		var room: float = ui.FULL - ui.LIST - 2.0 * ui.MARGIN - 8.0
		var least: float = page.get_combined_minimum_size().x
		var rows := []
		widest(page, room, rows)
		var fits: bool = least <= room and ui.panel.size.x <= ui.FULL + 0.5
		failures += int(not fits)
		print("FITS page %d: its least width %d px, the page's room %d px (the panel %d wide for %d)%s" % [k, int(least), int(room), int(ui.panel.size.x), int(ui.FULL), "" if fits else ": TOO WIDE"])
		for line in rows.slice(0, 8):
			print("FITS   " + line)
		if out_folder != "":
			await RenderingServer.frame_post_draw
			get_viewport().get_texture().get_image().save_png("%s/page_%d.png" % [out_folder, k])
	print("FITS PASS" if failures == 0 else "FITS FAIL: %d pages wider than the panel has room for" % failures)
	get_tree().quit()
