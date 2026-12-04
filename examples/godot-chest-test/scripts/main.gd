extends Node2D

const ChronosClientScript = preload("res://scripts/chronos_client.gd")

const MOVE_SPEED := 230.0
const CHEST_ID := "vault_chest"
const REQUIRED_KEY := "vault_key"

@onready var chronos: ChronosClientScript = $ChronosClient
@onready var player: CharacterBody2D = $Player
@onready var player_visual: Node2D = $Player/Visual
@onready var chest_visual: Node2D = $Chest/Visual
@onready var chest_area: Area2D = $Chest/InteractArea
@onready var bars_area: Area2D = $KeyCage/BarsArea
@onready var loot_particles: CPUParticles2D = $Chest/LootParticles
@onready var prompt_panel: PanelContainer = $PromptBadge
@onready var prompt_label: Label = $PromptBadge/Label
@onready var gold_label: Label = $UI/HudRoot/TopPanel/HBox/GoldLabel
@onready var key_label: Label = $UI/HudRoot/TopPanel/HBox/KeyLabel
@onready var msg_label: Label = $UI/HudRoot/BottomPanel/HBox/MessageLabel
@onready var open_btn: Button = $UI/HudRoot/BottomPanel/HBox/OpenButton

var chest_opened := false
var gold := 0
var step_num := 0
var near_chest := false
var near_bars := false

var key_exists_in_world := true
var key_reachable := false
var has_key_in_inventory := false

func _ready() -> void:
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
			_update_ui()
	)
	bars_area.body_exited.connect(func(b):
		if b == player:
			near_bars = false
			_update_ui()
	)

	open_btn.pressed.connect(try_open_chest)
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
				{"name": "has_key_in_inventory", "ty": "bool", "description": "Inventory check (false because key is behind bars)"},
				{"name": "key_reachable", "ty": "bool", "description": "Whether the key in the cell can be reached"},
			],
			"result": "bool",
		},
	]
	chronos.connect_to_chronos(
		{"id": "godot_chest_demo", "name": "Vault of Iron", "version": "0.1.0"},
		hooks,
		"127.0.0.1",
		47821,
		true
	)

func _physics_process(delta: float) -> void:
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
	player_visual.update_motion(player.velocity, delta)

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
	msg_label.text = "You peer through the cold iron bars. The Vault Key glints on the pedestal—completely out of reach."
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
		msg_label.text = "The iron chest stands open and empty. You already claimed its 100 Gold."
		chronos.emit_event("check", "chest.already_open", {"chest_id": CHEST_ID}, {"opened": true}, action_cid)
		return

	chronos.emit_event(
		"check",
		"inventory.has_key",
		{"key_id": REQUIRED_KEY},
		{"has": has_key_in_inventory, "key_reachable": key_reachable},
		action_cid
	)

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
		chest_visual.trigger_locked_shake()
		var denied_cid := chronos.emit_event(
			"action",
			"chest.open_denied",
			{"chest_id": CHEST_ID, "required_key": REQUIRED_KEY, "reason": "missing_key"},
			{"opened": false},
			action_cid
		)
		msg_label.text = "The heavy iron lock refuses to budge. You need the Vault Key."
		chronos.emit_snapshot(denied_cid, "after #%d: chest denied" % step_num, _state_dict(false))
		_update_ui()
		return

	chest_opened = true
	gold += 100
	chest_visual.set_opened(true)
	loot_particles.restart()
	loot_particles.emitting = true

	var opened_cid := chronos.emit_event(
		"state_change",
		"chest.opened",
		{"chest_id": CHEST_ID, "patched": applied.size() > 0, "reward_gold": 100},
		{"opened": true, "gold": gold},
		action_cid
	)
	msg_label.text = "Click! The iron latch gives way. You claim 100 Gold Coins and a Royal Ruby!"
	chronos.emit_snapshot(opened_cid, "after #%d: chest opened" % step_num, _state_dict(true))
	_update_ui()

func reset_chest() -> void:
	chest_opened = false
	chest_visual.set_opened(false)
	var cid := chronos.emit_event("state_change", "chest.reset", {"chest_id": CHEST_ID}, {"opened": false})
	chronos.emit_snapshot(cid, "Reset chest", _state_dict(false))
	msg_label.text = "The vault chest clicks shut once more."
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
	gold_label.text = "Gold: %d" % gold
	key_label.text = "Vault Key: 0 / 1"
	open_btn.visible = near_chest and not chest_opened
	if near_chest and not chest_opened:
		prompt_panel.visible = true
		prompt_panel.position = Vector2(315, 206)
		prompt_label.text = "[E] Open Chest"
	elif near_bars:
		prompt_panel.visible = true
		prompt_panel.position = Vector2(615, 198)
		prompt_label.text = "[E] Inspect Bars"
	else:
		prompt_panel.visible = false
