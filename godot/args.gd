extends RefCounted
## The run's own arguments (the command line's after --), and on the Quest the lines of user://launch_args too, one
## argument a line: Android keeps launch arguments from an app's exported activities, so a test in the headset writes
## them there instead (a debug build: adb shell run-as <package> writes the app's files/, its user://). The file is read
## once, at the first ask, and deleted, so only the run it was written for takes them. Scripts preload it (const Args).

const LAUNCH_ARGS := "user://launch_args"

static var words := PackedStringArray()
static var read := false


static func user() -> PackedStringArray:
	if not read:
		read = true
		words = OS.get_cmdline_user_args()
		if FileAccess.file_exists(LAUNCH_ARGS):
			for line in FileAccess.get_file_as_string(LAUNCH_ARGS).split("\n", false):
				if line.strip_edges() != "":
					words.append(line.strip_edges())
			DirAccess.remove_absolute(LAUNCH_ARGS)
			print("launch args: %s" % " ".join(words))
	return words
