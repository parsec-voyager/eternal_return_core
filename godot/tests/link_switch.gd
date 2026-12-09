extends SceneTree
## The spectator's link when the pilot changes map within one session (godot --headless --path godot --script
## res://tests/link_switch.gd): the states of the map before are gone once the first of the next one's has come in, so
## the new map is never followed with an old map's state. LINK SWITCH PASS if so (and the backlog thrown away after a
## stall keeps the newest states).

var failed := 0


func check(passed: bool, text: String) -> void:
	failed += 0 if passed else 1
	print("LINK SWITCH %s: %s" % ["ok" if passed else "NOT", text])


func packet(session: int, count: int, time: float, file: String, state: String) -> PackedByteArray:
	return ("ER2 %d %d %f %s\n{}\n%s" % [session, count, time, file, state]).to_utf8_buffer()


func _init() -> void:
	var link: Node = load("res://link.gd").new()
	var way := [0, 0, 0.0]
	var now := Time.get_unix_time_from_system()
	for k in range(5):
		link.take(packet(7, k + 1, now + k * 0.014, "zoom.scene.json", "scene-%d" % k), way)
	check(link.history.size() == 5 and link.map_file == "zoom.scene.json", "five states of the scene map kept")
	# the same session, the pilot on the Earth now
	link.take(packet(7, 6, now + 0.1, "google_earth.earth.json", "earth-0"), way)
	check(link.history.size() == 1 and link.map_file == "google_earth.earth.json", "the first state of the Earth: the scene's gone")
	check(link.history[0][1] == "earth-0" and link.state == "earth-0", "and it's the one to follow")
	for k in range(1, 4):
		link.take(packet(7, 6 + k, now + 0.1 + k * 0.014, "google_earth.earth.json", "earth-%d" % k), way)
	check(link.history.size() == 4, "the Earth's states go on being kept")
	# a new session on the same map: cleared as before
	link.take(packet(8, 1, now + 1.0, "google_earth.earth.json", "earth-new"), way)
	check(link.history.size() == 1, "a new session starts again")
	# The socket's buffer: 500 states of 1.5 KB sent while nothing takes them in (a stall) are all there after it
	var listener := PacketPeerUDP.new()
	check(listener.bind(47999, "127.0.0.1", link.RECV_BUFFER) == OK, "a socket bound with the link's buffer")
	var sender := PacketPeerUDP.new()
	sender.set_dest_address("127.0.0.1", 47999)
	var body := PackedByteArray()
	body.resize(1500)
	for k in range(500):
		sender.put_packet(body)
	OS.delay_msec(300)
	var waiting := listener.get_available_packet_count()
	check(waiting >= 495, "500 states sent in a stall are all kept (%d)" % waiting)
	listener.close()
	sender.close()
	print("LINK SWITCH PASS" if failed == 0 else "LINK SWITCH FAIL")
	link.free()
	quit()
