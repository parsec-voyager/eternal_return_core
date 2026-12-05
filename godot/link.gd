extends Node
## The link between a pilot and those watching it fly (the spectator view): the pilot sends its flight's state each
## frame (its map's flight_state(), as drawn), a spectator keeps the latest and follows it (fly.gd's following).
## Every packet is a whole state, so one lost or late costs nothing but its frame: the next one is all there is to
## know. Over Wi-Fi a datagram each (UDP): a spectator announces itself on the network every second (a broadcast on
## BEACON_PORT, and to this machine itself: two windows of one Mac), and a pilot sends to every spectator it has heard
## from in the last few seconds, and to a host named outright (--send-state=<host>). Over the headset's cable a
## stream (TCP): the pilot connects to this machine's own STATE_PORT, which `adb reverse tcp:47475 tcp:47475` carries
## to the Mac's, where the spectator listens.
##
## A packet: a line "ER1 <session> <count> <time> <map's file>", then the state's text. The session is the pilot's
## run (a pilot started again counts from 1 again, and is followed again), the count orders the packets (an older one
## arriving after a newer is dropped), the time is the pilot's clock (s since 1970: a delay read off it is right
## between two windows of one machine, and off by the clocks' difference between two), and the map's file lets a
## spectator load the map the pilot is on.

const BEACON_PORT := 47474
const STATE_PORT := 47475
const BEACON := "ER SPECTATOR 1"
## A spectator announces itself this often (s), and a pilot forgets one not heard from for this long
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
## A test's --link-drop=<share>: that share of a pilot's packets left unsent, by a fixed sequence
var drop := 0.0
var dice := RandomNumberGenerator.new()

## A spectator's: the socket states arrive on, the one it announces itself with, the cable's listener and its streams
## (each with the text read and not yet a whole packet), and the newest packet: its session and count, its state,
## its map's file and the pilot's time on it
var beacon := PacketPeerUDP.new()
var beacon_sent := -BEACON_EVERY
var server := TCPServer.new()
var streams: Array = []
var latest_session := 0
var latest_count := 0
var state := ""
var map_file := ""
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


## A pilot's link: listening for spectators, and sending to host too if one is named
func start_pilot(host: String) -> void:
	pilot = true
	named = host
	session = int(Time.get_unix_time_from_system() * 1000.0) % 1000000000
	dice.seed = 1
	var error := socket.bind(BEACON_PORT)
	if error != OK:
		# (another pilot on this machine has it: a named host and the cable still work)
		push_warning("link: no listening for spectators on port %d (%s)" % [BEACON_PORT, error_string(error)])
		socket.bind(0)


## A spectator's link: taking states in by datagram and by the cable's stream, and announcing itself
func start_spectator() -> void:
	var error := socket.bind(STATE_PORT)
	if error != OK:
		push_error("link: no listening on port %d (%s): another spectator running?" % [STATE_PORT, error_string(error)])
	error = server.listen(STATE_PORT)
	if error != OK:
		push_warning("link: no listening for the cable on port %d (%s)" % [STATE_PORT, error_string(error)])
	beacon.set_broadcast_enabled(true)


func _process(delta: float) -> void:
	clock += delta
	if pilot:
		hear_spectators()
	else:
		announce()
		take_in()


## A pilot's frame: the state sent to every spectator heard from, the host named, and down the cable
func send(text: String, file: String) -> void:
	count += 1
	if drop > 0.0 and dice.randf() < drop:
		return
	var packet := ("ER1 %d %d %s %s\n%s" % [session, count, Time.get_unix_time_from_system(), file, text]).to_utf8_buffer()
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


func announce() -> void:
	if clock - beacon_sent < BEACON_EVERY:
		return
	beacon_sent = clock
	var words := ("%s %d" % [BEACON, STATE_PORT]).to_utf8_buffer()
	for address in ["255.255.255.255", "127.0.0.1"]:
		beacon.set_dest_address(address, BEACON_PORT)
		beacon.put_packet(words)


func take_in() -> void:
	while socket.get_available_packet_count() > 0:
		take(socket.get_packet())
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
			take(bytes.slice(4, 4 + length))
			bytes = bytes.slice(4 + length)
		stream[1] = bytes


## A packet taken in: kept if it's newer than the newest (or a new session's first)
func take(packet: PackedByteArray) -> void:
	var text := packet.get_string_from_utf8()
	var end := text.find("\n")
	var words := text.substr(0, maxi(end, 0)).split(" ")
	if end < 0 or words.size() < 5 or words[0] != "ER1":
		return
	received += 1
	var of := int(words[1])
	var n := int(words[2])
	if of == latest_session and n <= latest_count:
		late += 1
		return
	if of == latest_session:
		missed += n - latest_count - 1
	else:
		print("link: following a pilot on %s" % words[4])
	latest_session = of
	latest_count = n
	sent_at = float(words[3])
	delay = Time.get_unix_time_from_system() - sent_at
	map_file = words[4]
	state = text.substr(end + 1)
