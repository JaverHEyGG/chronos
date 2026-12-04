extends Node

signal connected_changed(is_connected: bool)

const DEFAULT_HOST := "127.0.0.1"
const DEFAULT_PORT := 47821
const PROTOCOL_VERSION := 1
const RETRY_INTERVAL_SEC := 3.0

var _peer := StreamPeerTCP.new()
var _handshake_sent := false
var _welcomed := false
var _rx_buffer := ""
var _next_cid := 1
var _next_req := 1
var _game_info: Dictionary = {}
var _hooks: Array = []
var _host := DEFAULT_HOST
var _port := DEFAULT_PORT
var _retry_timer := 0.0
var _auto_retry := false

var session_id := ""
var recording_id := ""

func is_chronos_ready() -> bool:
	return _welcomed and _peer.get_status() == StreamPeerTCP.STATUS_CONNECTED

func connect_to_chronos(
		game_info: Dictionary,
		hooks: Array,
		host: String = DEFAULT_HOST,
		port: int = DEFAULT_PORT,
		auto_retry: bool = true) -> void:
	disconnect_from_chronos()
	_game_info = game_info
	_hooks = hooks
	_host = host
	_port = port
	_auto_retry = auto_retry
	_start_connect()

func _start_connect() -> void:
	_handshake_sent = false
	_welcomed = false
	_rx_buffer = ""
	_next_cid = 1
	_next_req = 1
	session_id = ""
	recording_id = ""
	_retry_timer = 0.0

	var err := _peer.connect_to_host(_host, _port)
	if err != OK:
		connected_changed.emit(false)

func disconnect_from_chronos() -> void:
	_auto_retry = false
	if _welcomed and _peer.get_status() == StreamPeerTCP.STATUS_CONNECTED:
		_send_json({"type": "bye"})
	_peer.disconnect_from_host()
	_handshake_sent = false
	_welcomed = false

func _process(delta: float) -> void:
	_peer.poll()
	var st := _peer.get_status()

	if st == StreamPeerTCP.STATUS_CONNECTED:
		if not _handshake_sent:
			_handshake_sent = true
			_peer.set_no_delay(true)
			_send_json({
				"type": "hello",
				"protocol": PROTOCOL_VERSION,
				"game": _game_info,
				"adapter": {"name": "godot-gdscript", "version": "0.1.0"},
				"capabilities": ["events", "snapshots", "decisions"],
				"hooks": _hooks,
			})
		_drain_incoming()
	elif st == StreamPeerTCP.STATUS_ERROR or (st == StreamPeerTCP.STATUS_NONE and _handshake_sent):
		var was_ready := _welcomed
		_handshake_sent = false
		_welcomed = false
		_peer.disconnect_from_host()
		if was_ready:
			connected_changed.emit(false)
	elif st == StreamPeerTCP.STATUS_NONE and _auto_retry:
		_retry_timer += delta
		if _retry_timer >= RETRY_INTERVAL_SEC:
			_start_connect()

func emit_event(
		kind: String,
		event_name: String,
		params: Dictionary = {},
		result: Variant = null,
		parent_cid: int = 0) -> int:
	var cid := _next_cid
	_next_cid += 1
	if not is_chronos_ready():
		return cid
	var msg := {
		"type": "event",
		"cid": cid,
		"kind": kind,
		"name": event_name,
		"params": params,
	}
	if result != null:
		msg["result"] = result
	if parent_cid > 0:
		msg["parent_cid"] = parent_cid
	_send_json(msg)
	return cid

func emit_snapshot(after_cid: int, label: String, state: Dictionary) -> void:
	if not is_chronos_ready():
		return
	_send_json({
		"type": "snapshot",
		"after_cid": after_cid,
		"label": label,
		"state": state,
	})

func decide(hook: String, context: Dictionary, default_value: Variant, timeout_ms: int = 400) -> Dictionary:
	if not is_chronos_ready():
		return {"value": default_value, "applied": []}

	var req_id := "req-%d" % _next_req
	_next_req += 1
	_send_json({
		"type": "decide",
		"request_id": req_id,
		"hook": hook,
		"context": context,
		"default": default_value,
	})

	var deadline := Time.get_ticks_msec() + timeout_ms
	while Time.get_ticks_msec() <= deadline:
		_peer.poll()
		if _peer.get_status() != StreamPeerTCP.STATUS_CONNECTED:
			break
		var lines := _read_lines()
		for line in lines:
			var parsed: Variant = JSON.parse_string(line)
			if parsed is Dictionary:
				var msg_type := str(parsed.get("type", ""))
				if msg_type == "decision" and str(parsed.get("request_id", "")) == req_id:
					return {
						"value": parsed.get("value", default_value),
						"applied": parsed.get("applied", []),
					}
				elif msg_type == "welcome":
					_handle_welcome(parsed)
		OS.delay_msec(2)

	return {"value": default_value, "applied": []}

func _drain_incoming() -> void:
	for line in _read_lines():
		var parsed: Variant = JSON.parse_string(line)
		if parsed is Dictionary:
			var msg_type := str(parsed.get("type", ""))
			if msg_type == "welcome":
				_handle_welcome(parsed)

func _handle_welcome(msg: Dictionary) -> void:
	_welcomed = true
	session_id = str(msg.get("session_id", ""))
	recording_id = str(msg.get("recording_id", ""))
	connected_changed.emit(true)

func _read_lines() -> Array[String]:
	var out: Array[String] = []
	var avail := _peer.get_available_bytes()
	if avail > 0:
		var res := _peer.get_data(avail)
		if res[0] == OK:
			var bytes: PackedByteArray = res[1]
			_rx_buffer += bytes.get_string_from_utf8()
	while true:
		var nl := _rx_buffer.find("\n")
		if nl < 0:
			break
		var line := _rx_buffer.substr(0, nl).strip_edges(false, true)
		_rx_buffer = _rx_buffer.substr(nl + 1)
		if not line.is_empty():
			out.append(line)
	return out

func _send_json(payload: Dictionary) -> void:
	var line := JSON.stringify(payload) + "\n"
	_peer.put_data(line.to_utf8_buffer())

func _exit_tree() -> void:
	disconnect_from_chronos()
