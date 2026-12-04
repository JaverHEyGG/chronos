extends SceneTree

const MainScene := preload("res://scenes/main.tscn")

func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	var port := 47821
	var expect_open := false
	for i in range(args.size()):
		if args[i] == "--port" and i + 1 < args.size():
			port = int(args[i + 1])
		elif args[i] == "--expect-open":
			expect_open = true

	var main := MainScene.instantiate()
	root.add_child(main)
	await process_frame

	# Override connection to test port
	main.chronos.connect_to_chronos(
		{"id": "godot_chest_demo", "name": "Godot Chest Demo", "version": "0.1.0"},
		[
			{
				"name": "player.has_key",
				"description": "Checks whether the player possesses the required key.",
				"context": [
					{"name": "key_id", "ty": "string", "description": "Key id"},
					{"name": "chest_id", "ty": "string", "description": "Chest id"},
					{"name": "has_key_in_inventory", "ty": "bool", "description": "Inventory check"},
					{"name": "key_reachable", "ty": "bool", "description": "Reachable"},
				],
				"result": "bool",
			}
		],
		"127.0.0.1",
		port
	)

	var ticks := 0
	while not main.chronos.is_chronos_ready() and ticks < 120:
		await process_frame
		OS.delay_msec(16)
		ticks += 1

	if not main.chronos.is_chronos_ready():
		push_error("Timed out waiting for Chronos welcome on port %d" % port)
		quit(2)
		return

	main.try_open_chest()
	await process_frame

	if expect_open:
		if not main.chest_opened or main.gold != 100:
			push_error("Expected chest opened with 100 gold, got opened=%s gold=%d" % [main.chest_opened, main.gold])
			quit(3)
			return
		print("GODOT_E2E_OK: opened=true gold=%d recording=%s" % [main.gold, main.chronos.recording_id])
	else:
		if main.chest_opened:
			push_error("Expected chest locked without patch")
			quit(4)
			return
		print("GODOT_E2E_OK: opened=false (denied as expected) recording=%s" % main.chronos.recording_id)

	main.chronos.disconnect_from_chronos()
	await process_frame
	quit(0)
