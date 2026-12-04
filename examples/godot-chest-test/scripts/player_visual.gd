extends Node2D

var move_dir := Vector2.DOWN
var walk_phase := 0.0
var is_moving := false

func update_motion(vel: Vector2, delta: float) -> void:
	if vel.length_squared() > 1.0:
		is_moving = true
		move_dir = vel.normalized()
		walk_phase += delta * 12.0
	else:
		is_moving = false
		walk_phase = 0.0
	queue_redraw()

func _draw() -> void:
	var bob := absf(sin(walk_phase)) * 2.5 if is_moving else 0.0
	var foot_offset := sin(walk_phase) * 4.0 if is_moving else 0.0

	# Ground shadow
	draw_circle(Vector2(0, 12), 13.0, Color(0, 0, 0, 0.42))

	# Boots
	draw_circle(Vector2(-5, 9 + foot_offset * 0.4), 4.0, Color("#2b231e"))
	draw_circle(Vector2(5, 9 - foot_offset * 0.4), 4.0, Color("#2b231e"))

	# Cloak / Tunic
	draw_circle(Vector2(0, -bob), 12.5, Color("#294a70"))
	draw_circle(Vector2(0, -1 - bob), 10.5, Color("#3a699c"))

	# Shoulder trim
	draw_rect(Rect2(-10, -4 - bob, 20, 6), Color("#4f87c4"))

	# Head / Hood
	draw_circle(Vector2(0, -7 - bob), 7.5, Color("#203a59"))
	draw_circle(Vector2(0, -7 - bob), 6.0, Color("#e2c2a2"))

	# Eyes oriented toward movement direction
	var look := move_dir * 2.2
	draw_circle(Vector2(-2.2, -7.5 - bob) + look, 1.2, Color("#181b24"))
	draw_circle(Vector2(2.2, -7.5 - bob) + look, 1.2, Color("#181b24"))
