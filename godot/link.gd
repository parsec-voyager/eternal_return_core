extends Node
## The link between a pilot and those watching it fly (the spectator view): the pilot sends its flight's state each
## frame (its map's flight_state(), as drawn), a spectator keeps the latest and follows it (fly.gd's following).
## Every packet is a whole state, so one lost or late costs nothing but its frame: the next one is all there is to
## know. Over Wi-Fi a datagram each (UDP): pilot and spectator each announce themselves on the network every second
## (a broadcast on BEACON_PORT, and to this machine itself: two windows of one Mac); a spectator that hears a pilot
## answers it straight (a headset hears no broadcasts, Android keeps them from an app: it's found by its own), and a
## pilot sends to every spectator it has heard from in the last few seconds, and to a host named outright
## (--send-state=<host>). Over the headset's cable a stream (TCP): the pilot connects to this machine's own
## STATE_PORT, which `adb reverse tcp:47475 tcp:47475` carries to the Mac's, where the spectator listens.
##
## A packet: a line "ER2 <session> <count> <time> <map's file>", a line of the pilot's own besides the map's state
## (JSON: its head's turn in the headset, the view it asks its spectators for), then the state's text. The session is
## the pilot's run (a pilot started again counts from 1 again, and is followed again), the count orders the packets
## (an older one arriving after a newer is dropped), the time is the pilot's (s since 1970 as it started, and its
## frames' time since), and the map's file lets a spectator load the map the pilot is on.
##
## A spectator shows the flight a little behind (shown()): the pilot's frames and its own don't fall together (72 a
## second in the headset, 60 on the screen), so each of its frames is the flight at its own moment, between the two
## states either side of it (ErFlight.blend()), not whichever came last. Behind by one of the pilot's updates and by
## how unevenly the packets have come lately (all but the latest tenth of them are there in time). Not ahead of the
## newest: guessing where the drone goes next overshoots every quick turn of the sticks. The two clocks' difference is
## taken as the least of the packets' delays lately.

const BEACON_PORT := 47474
const STATE_PORT := 47475
const BEACON := "ER SPECTATOR 1"
const PILOT_BEACON := "ER PILOT 1"
## A spectator announces itself this often (s), and a pilot forgets one not heard from for this long
## The spectator's socket takes in this many bytes of datagrams between its frames (Godot's own 64 KiB held some forty
## states: a stall loading the pilot's map, a few seconds, filled it, and every state after it was warned of and dropped)
const RECV_BUFFER := 1 << 20
## After a stall, the states that piled up are thrown away but this many of the newest (about 1.7 s of a headset's 72 a
## second): the newest is what's followed, and taking in hundreds at once would be a stall of its own
const BACKLOG := 120
const BEACON_EVERY := 1.0
const BEACON_KEPT := 5.0
## A pilot tries the cable's stream again this often (s) while it's not connected
const CABLE_EVERY := 2.0

var pilot := false
var session := 0
var count := 0
## A pilot's: the spectators heard from (address: [port, when last heard, s]), the host named outright, the socket it
## listens for beacons and sends on, and the cable's stream
var spectators := {}
var named := ""
var socket := PacketPeerUDP.new()
var cable := StreamPeerTCP.new()
var cable_tried := -CABLE_EVERY
var clock := 0.0
## A pilot's packets' time: when it started (s since 1970) and its frames' own time since (clock), not the clock on the
## wall as each is sent: the states are the flight at its frames' times, and a spectator places them by these
var started := 0.0
## A test's --link-drop=<share>: that share of a pilot's packets left unsent, by a fixed sequence
var drop := 0.0
var dice := RandomNumberGenerator.new()

## A spectator's: the socket states arrive on, the one it announces itself with, the cable's listener and its streams
## (each with the text read and not yet a whole packet), and the newest packet: its session and count, its state,
## its map's file and the pilot's time on it
var beacon := PacketPeerUDP.new()
var hearing := PacketPeerUDP.new()
var beacon_sent := -BEACON_EVERY
var server := TCPServer.new()
var streams: Array = []
var latest_session := 0
var latest_count := 0
var state := ""
var map_file := ""
var extras := {}
## The newest packets, oldest first ([the pilot's time, the state, its own line]: HISTORY of them), the two clocks'
## difference by each of the last OFFSETS packets (this clock less the pilot's: the least is the nearest to the true
## one), and the pilot's update time (s, smoothed)
const HISTORY := 12
const OFFSETS := 240
var history: Array = []
var offsets := PackedFloat64Array()
var update := 1.0 / 72.0
## A test's --link-raw: the newest state shown as it comes, to hold the smoothing against
var raw := false
## The map this spectator has loaded (main.gd's: its file), so a state for another isn't followed while the pilot's
## map is being loaded
var loaded := ""
var sent_at := 0.0
## What a spectator has taken in: packets, those that came too late (older than the newest), those never seen (the
## counts skipped), and the newest one's delay (s, by the two clocks)
var received := 0
var late := 0
var missed := 0
var delay := 0.0
## The same by the way they came, over the air (datagrams) and down the cable (the stream): how many, how many of
## them first of their count, and the last one's delay
var by_air := [0, 0, 0.0]
var by_cable := [0, 0, 0.0]


## A pilot's link: listening for spectators, and sending to host too if one is named
func start_pilot(host: String) -> void:
	pilot = true
	named = host
	started = Time.get_unix_time_from_system()
	session = int(started * 1000.0) % 1000000000
	dice.seed = 1
	var error := socket.bind(BEACON_PORT)
	if error != OK:
		# (another pilot on this machine has it: a named host and the cable still work)
		push_warning("link: no listening for spectators on port %d (%s)" % [BEACON_PORT, error_string(error)])
		socket.bind(0)
	beacon.set_broadcast_enabled(true)


## A spectator's link: taking states in by datagram and by the cable's stream, and announcing itself
func start_spectator() -> void:
	started = Time.get_unix_time_from_system()
	var error := socket.bind(STATE_PORT, "*", RECV_BUFFER)
	if error != OK:
		push_error("link: no listening on port %d (%s): another spectator running?" % [STATE_PORT, error_string(error)])
	error = server.listen(STATE_PORT)
	if error != OK:
		push_warning("link: no listening for the cable on port %d (%s)" % [STATE_PORT, error_string(error)])
	beacon.set_broadcast_enabled(true)
	# (pilots' announcements: a second window of this Mac flying has the port already, and is found by its hearing
	# this spectator's own)
	hearing.bind(BEACON_PORT)


func _process(delta: float) -> void:
	clock += delta
	if pilot:
		announce(PILOT_BEACON, socket.get_local_port())
		hear_spectators()
	else:
		announce(BEACON, STATE_PORT)
		take_in()


## A pilot's frame: the state sent to every spectator heard from, the host named, and down the cable
func send(text: String, file: String, own: String) -> void:
	count += 1
	if drop > 0.0 and dice.randf() < drop:
		return
	var packet := ("ER2 %d %d %s %s\n%s\n%s" % [session, count, started + clock, file, own, text]).to_utf8_buffer()
	var to := {}
	if named != "":
		to[named] = STATE_PORT
	for address in spectators:
		to[address] = spectators[address][0]
	for address in to:
		socket.set_dest_address(address, to[address])
		socket.put_packet(packet)
	cable.poll()
	if cable.get_status() == StreamPeerTCP.STATUS_CONNECTED:
		# (a stream has no packets of its own: each is told by its length first)
		cable.put_32(packet.size())
		cable.put_data(packet)
	elif cable.get_status() != StreamPeerTCP.STATUS_CONNECTING and clock - cable_tried >= CABLE_EVERY:
		cable_tried = clock
		cable = StreamPeerTCP.new()
		cable.connect_to_host("127.0.0.1", STATE_PORT)


func hear_spectators() -> void:
	while socket.get_available_packet_count() > 0:
		var words := socket.get_packet().get_string_from_utf8().split(" ")
		if words.size() == 4 and " ".join(words.slice(0, 3)) == BEACON:
			var address := socket.get_packet_ip()
			if not spectators.has(address):
				print("link: a spectator at %s" % address)
			spectators[address] = [int(words[3]), clock]
	for address in spectators.keys():
		if clock - spectators[address][1] > BEACON_KEPT:
			print("link: the spectator at %s gone" % address)
			spectators.erase(address)


## This end announced on the network and to this machine: a spectator with the port it takes states on, a pilot with
## the one it hears spectators on
func announce(words: String, port: int) -> void:
	if clock - beacon_sent < BEACON_EVERY:
		return
	beacon_sent = clock
	var packet := ("%s %d" % [words, port]).to_utf8_buffer()
	for address in ["255.255.255.255", "127.0.0.1"]:
		beacon.set_dest_address(address, BEACON_PORT)
		beacon.put_packet(packet)


func take_in() -> void:
	# (a pilot heard announcing itself is answered where it listens: it may hear no broadcast)
	while hearing.get_available_packet_count() > 0:
		var words := hearing.get_packet().get_string_from_utf8().split(" ")
		if words.size() == 4 and " ".join(words.slice(0, 3)) == PILOT_BEACON:
			beacon.set_dest_address(hearing.get_packet_ip(), int(words[3]))
			beacon.put_packet(("%s %d" % [BEACON, STATE_PORT]).to_utf8_buffer())
	for i in range(maxi(socket.get_available_packet_count() - BACKLOG, 0)):
		socket.get_packet()
	while socket.get_available_packet_count() > 0:
		take(socket.get_packet(), by_air)
	while server.is_connection_available():
		streams.append([server.take_connection(), PackedByteArray()])
		print("link: a pilot on the cable")
	for stream in streams.duplicate():
		var peer: StreamPeerTCP = stream[0]
		peer.poll()
		if peer.get_status() != StreamPeerTCP.STATUS_CONNECTED:
			streams.erase(stream)
			continue
		var waiting := peer.get_available_bytes()
		if waiting > 0:
			stream[1].append_array(peer.get_data(waiting)[1])
		# (whole packets off the front: a length, then that many bytes)
		var bytes: PackedByteArray = stream[1]
		while bytes.size() >= 4:
			var length := bytes.decode_u32(0)
			if bytes.size() < 4 + length:
				break
			take(bytes.slice(4, 4 + length), by_cable)
			bytes = bytes.slice(4 + length)
		stream[1] = bytes


## A packet taken in: kept if it's newer than the newest (or a new session's first)
func take(packet: PackedByteArray, way: Array) -> void:
	var text := packet.get_string_from_utf8()
	var end := text.find("\n")
	var words := text.substr(0, maxi(end, 0)).split(" ")
	var second := text.find("\n", end + 1)
	if end < 0 or second < 0 or words.size() < 5 or words[0] != "ER2":
		return
	received += 1
	var of := int(words[1])
	var n := int(words[2])
	way[0] += 1
	way[2] = Time.get_unix_time_from_system() - float(words[3])
	if of == latest_session and n <= latest_count:
		late += 1
		return
	if of == latest_session:
		missed += n - latest_count - 1
	# A new session, or the pilot on another map within one: the states kept are of the other flight, a map of another
	# kind, and were followed by this end's new map for its first frames ("following: a scene map's flight state, for
	# a earth map")
	var fresh := of != latest_session or words[4] != map_file
	if fresh:
		print("link: following a pilot on %s" % words[4])
		history.clear()
		offsets.clear()
	way[1] += 1
	latest_session = of
	latest_count = n
	sent_at = float(words[3])
	delay = Time.get_unix_time_from_system() - sent_at
	map_file = words[4]
	var own = JSON.parse_string(text.substr(end + 1, second - end - 1))
	extras = own if own is Dictionary else {}
	state = text.substr(second + 1)
	if not history.is_empty() and sent_at > history[history.size() - 1][0]:
		update = lerpf(update, minf(sent_at - history[history.size() - 1][0], 0.1), 0.05)
	history.append([sent_at, state, extras])
	if history.size() > HISTORY:
		history.pop_front()
	# (by this end's frames' own time too: its pictures are of its frames' moments, not of the clock on the wall)
	offsets.append(started + clock - sent_at)
	if offsets.size() > OFFSETS:
		offsets.remove_at(0)


## The flight to show now: one update behind the pilot's newest by its own clock, between the two states either side
## of that moment; the newest itself once the pilot has stopped sending, the oldest kept if all are newer. "" before
## the first.
func shown() -> String:
	if history.is_empty():
		return ""
	if raw:
		extras = history[history.size() - 1][2]
		return state
	var sorted := offsets.duplicate()
	sorted.sort()
	var least := sorted[0]
	var uneven := sorted[sorted.size() * 9 / 10] - least
	var at := started + clock - least - update - uneven
	extras = history[history.size() - 1][2]
	for k in range(history.size() - 1, 0, -1):
		var before: Array = history[k - 1]
		var after: Array = history[k]
		if before[0] <= at:
			if at >= after[0]:
				return after[1]
			extras = after[2]
			return ClassDB.class_call_static("ErFlight", "blend", before[1], after[1], (at - before[0]) / (after[0] - before[0]))
	return history[0][1]
