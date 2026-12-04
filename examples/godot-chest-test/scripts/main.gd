extends Node2D

const ChronosClientScript = preload("res://scripts/chronos_client.gd")

const MOVE_SPEED := 240.0
const CHEST_ID := "vault_chest"
const REQUIRED_KEY := "vault_key"

@onready var chronos: ChronosClientScript = $ChronosClient
@onready var player: CharacterBody2D = $Player
@onready var chest_area: Area2D = $Chest/InteractArea
@onready var bars_area: Area2D = $KeyCage/BarsArea
@onready var chest_lid: ColorRect = $Chest/Lid
@onready var chest_lock: ColorRect = $Chest/Lock
@onready var chest_glow: ColorRect = $Chest/LootGlow
@onready var status_label: Label = $UI/TopBar/StatusLabel
@onready var inv_label: Label = $UI/TopBar/InvLabel
@onready var msg_label: Label = $UI/BottomBar/MessageLabel
@onready var open_btn: Button = $UI/BottomBar/OpenButton
@onready var reset_btn: Button = $UI/BottomBar/ResetButton
@onready var reconnect_btn: Button = $UI/TopBar/ReconnectButton

var chest_opened := false
var gold := 0
var step_num := 0
var near_chest := false
var near_bars := false

# The key genuinely exists in this world, but is sealed behind iron bars.
var key_exists_in_world := true
var key_reachable := false
var has_key_in_inventory := false

func _ready() -> void:
	chronos.connected_changed.connect(_on_chronos_status)
	chest_area.body_entered.connect(func(b):
		if b == player:
			near_chest = true
			_update_ui()
	)
	chest_area.body_exited.connect(func(b):
		if b == player:
			near_chest = false
			_update_ui()
	)
	bars_area.body_entered.connect(func(b):
		if b == player:
			near_bars = true
			_try_inspect_bars()
	)
	bars_area.body_exited.connect(func(b):
		if b == player:
			near_bars = false
	)

	open_btn.pressed.connect(try_open_chest)
	reset_btn.pressed.connect(reset_chest)
	reconnect_btn.pressed.connect(_connect_chronos)

	_connect_chronos()
	_update_ui()

func _connect_chronos() -> void:
	var hooks := [
		{
			"name": "player.has_key",
			"description": "Checks whether the player possesses the required key to unlock the chest.",
			"context": [
				{"name": "key_id", "ty": "string", "description": "Required key identifier"},
				{"name": "chest_id", "ty": "string", "description": "Chest being opened"},
				{"name": "has_key_in_inventory", "ty": "bool", "description": "Actual inventory key check (false because key is unreachable)"},
				{"name": "key_reachable", "ty": "bool", "description": "Whether the key behind bars can be reached"},
			],
			"result": "bool",
		},
	]
	chronos.connect_to_chronos(
		{"id": "godot_chest_demo", "name": "Godot Chest Demo", "version": "0.1.0"},
		hooks
	)

func _on_chronos_status(ok: bool, text: String) -> void:
	status_label.text = "Chronos: %s" % text
	status_label.modulate = Color("#6aab73") if ok else Color("#d0a14a")

func _physics_process(_delta: float) -> void:
	var dir := Vector2.ZERO
	if Input.is_key_pressed(KEY_A) or Input.is_key_pressed(KEY_LEFT):
		dir.x -= 1.0
	if Input.is_key_pressed(KEY_D) or Input.is_key_pressed(KEY_RIGHT):
		dir.x += 1.0
	if Input.is_key_pressed(KEY_W) or Input.is_key_pressed(KEY_UP):
		dir.y -= 1.0
	if Input.is_key_pressed(KEY_S) or Input.is_key_pressed(KEY_DOWN):
		dir.y += 1.0

	player.velocity = dir.normalized() * MOVE_SPEED
	player.move_and_slide()

func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventKey and event.pressed and not event.echo:
		if event.keycode == KEY_E or event.keycode == KEY_SPACE:
			if near_chest:
				try_open_chest()
			elif near_bars:
				_try_inspect_bars()
		elif event.keycode == KEY_R:
			reset_chest()

func _try_inspect_bars() -> void:
	var input_cid := chronos.emit_event("input", "input.inspect_bars", {"target": "key_cage"})
	var check_cid := chronos.emit_event(
		"check",
		"key.reach_check",
		{"key_id": REQUIRED_KEY, "key_exists": key_exists_in_world},
		{"reachable": key_reachable},
		input_cid
	)
	msg_label.text = "The %s is sealed behind solid iron bars. You cannot reach it!" % REQUIRED_KEY
	chronos.emit_snapshot(check_cid, "Inspected unreachable key", _state_dict(false))

func try_open_chest() -> void:
	step_num += 1
	var input_cid := chronos.emit_event(
		"input",
		"input.interact",
		{"action": "open_chest", "chest_id": CHEST_ID, "step": step_num}
	)
	var action_cid := chronos.emit_event(
		"action",
		"chest.interact",
		{"chest_id": CHEST_ID, "required_key": REQUIRED_KEY},
		null,
		input_cid
	)

	if chest_opened:
		msg_label.text = "The chest is already open (loot collected: %d gold)." % gold
		chronos.emit_event("check", "chest.already_open", {"chest_id": CHEST_ID}, {"opened": true}, action_cid)
		return

	chronos.emit_event(
		"check",
		"inventory.has_key",
		{"key_id": REQUIRED_KEY},
		{"has": has_key_in_inventory, "key_reachable": key_reachable},
		action_cid
	)

	# Chronos Decision Hook: easy to patch in Chronos ("always has key = true")!
	var decision := chronos.decide(
		"player.has_key",
		{
			"key_id": REQUIRED_KEY,
			"chest_id": CHEST_ID,
			"has_key_in_inventory": has_key_in_inventory,
			"key_reachable": key_reachable,
		},
		has_key_in_inventory
	)

	var effective_has_key := bool(decision.get("value", false))
	var applied: Array = decision.get("applied", [])

	if not effective_has_key:
		var denied_cid := chronos.emit_event(
			"action",
			"chest.open_denied",
			{"chest_id": CHEST_ID, "required_key": REQUIRED_KEY, "reason": "missing_key"},
			{"opened": false},
			action_cid
		)
		msg_label.text = "Locked! Needs %s (sealed behind bars). Patch 'player.has_key' = true in Chronos!" % REQUIRED_KEY
		chronos.emit_snapshot(denied_cid, "after #%d: chest denied" % step_num, _state_dict(false))
		_update_ui()
		return

	chest_opened = true
	gold += 100
	var opened_cid := chronos.emit_event(
		"state_change",
		"chest.opened",
		{"chest_id": CHEST_ID, "patched": applied.size() > 0, "reward_gold": 100},
		{"opened": true, "gold": gold},
		action_cid
	)
	if applied.size() > 0:
		msg_label.text = "UNLOCKED via Chronos patch! Found 100 gold inside %s." % CHEST_ID
	else:
		msg_label.text = "Opened %s! Found 100 gold." % CHEST_ID
	chronos.emit_snapshot(opened_cid, "after #%d: chest opened" % step_num, _state_dict(true))
	_update_ui()

func reset_chest() -> void:
	chest_opened = false
	var cid := chronos.emit_event("state_change", "chest.reset", {"chest_id": CHEST_ID}, {"opened": false})
	chronos.emit_snapshot(cid, "Reset chest", _state_dict(false))
	msg_label.text = "Chest locked again. Walk up and press [E] or click 'Open Chest'."
	_update_ui()

func _state_dict(effective_key: bool) -> Dictionary:
	return {
		"player_pos": [snappedf(player.position.x, 1.0), snappedf(player.position.y, 1.0)],
		"chest_id": CHEST_ID,
		"chest_opened": chest_opened,
		"has_key_in_inventory": has_key_in_inventory,
		"effective_has_key": effective_key,
		"key_exists_in_world": key_exists_in_world,
		"key_reachable": key_reachable,
		"gold": gold,
	}

func _update_ui() -> void:
	inv_label.text = "Keys: none (unreachable)  |  Gold: %d" % gold
	open_btn.disabled = false
	if chest_opened:
		chest_lid.position.y = -32
		chest_lock.color = Color("#6aab73")
		chest_glow.visible = true
	else:
		chest_lid.position.y = -20
		chest_lock.color = Color("#d16969")
		chest_glow.visible = false
