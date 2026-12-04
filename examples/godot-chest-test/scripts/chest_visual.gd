extends Node2D

var opened := false
var open_progress := 0.0
var shake_timer := 0.0
var time_sec := 0.0

func trigger_locked_shake() -> void:
	shake_timer = 0.28

func set_opened(is_opened: bool) -> void:
	opened = is_opened

func _process(delta: float) -> void:
	time_sec += delta
	var target := 1.0 if opened else 0.0
	open_progress = move_toward(open_progress, target, delta * 5.0)
	if shake_timer > 0.0:
		shake_timer = maxf(0.0, shake_timer - delta)
	queue_redraw()

func _draw() -> void:
	var sx := 0.0
	if shake_timer > 0.0:
		sx = sin(shake_timer * 65.0) * 4.5 * (shake_timer / 0.28)
	var ox := sx

	# Soft floor shadow
	draw_rect(Rect2(-34 + ox, 14, 68, 16), Color(0, 0, 0, 0.45))

	# Treasure glow when open
	if open_progress > 0.05:
		var pulse := 0.88 + 0.12 * sin(time_sec * 4.0)
		draw_circle(Vector2(ox, -10), 46.0 * open_progress * pulse, Color(1.0, 0.82, 0.28, 0.20 * open_progress))

	# Chest body (lower oak & iron)
	draw_rect(Rect2(-30 + ox, -8, 60, 30), Color("#4a2d1b"))
	draw_rect(Rect2(-28 + ox, -6, 56, 26), Color("#6b4228"))
	# Horizontal wood planks
	draw_line(Vector2(-28 + ox, 3), Vector2(28 + ox, 3), Color("#4a2d1b"), 1.5)
	draw_line(Vector2(-28 + ox, 12), Vector2(28 + ox, 12), Color("#4a2d1b"), 1.5)

	# Dark interior + pile of gold when opened
	if open_progress > 0.05:
		draw_rect(Rect2(-26 + ox, -10, 52, 10), Color("#18110c"))
		# Gold coins inside
		for i in range(7):
			var cx := -18.0 + i * 6.0 + ox
			var cy := -6.0 - (i % 2) * 2.5
			draw_circle(Vector2(cx, cy), 4.0, Color("#f1c644"))
			draw_circle(Vector2(cx - 1, cy - 1), 1.5, Color("#fff3b0"))
		# Ruby gem
		draw_circle(Vector2(ox, -9), 4.5, Color("#e0445a"))

	# Iron straps on lower body
	draw_rect(Rect2(-24 + ox, -8, 6, 30), Color("#3d434f"))
	draw_rect(Rect2(18 + ox, -8, 6, 30), Color("#3d434f"))
	draw_rect(Rect2(-30 + ox, -8, 60, 30), Color("#262a33"), false, 2.0)

	# Lid (lifts upward as open_progress -> 1)
	var lid_lift := open_progress * 18.0
	var lid_rect := Rect2(-32 + ox, -25 - lid_lift, 64, 19)
	draw_rect(lid_rect, Color("#563520"))
	draw_rect(Rect2(-30 + ox, -23 - lid_lift, 60, 15), Color("#7d4e30"))
	draw_rect(Rect2(-30 + ox, -23 - lid_lift, 60, 4), Color("#94603d"))
	# Lid iron straps
	draw_rect(Rect2(-24 + ox, -25 - lid_lift, 6, 19), Color("#4a5160"))
	draw_rect(Rect2(18 + ox, -25 - lid_lift, 6, 19), Color("#4a5160"))
	draw_rect(lid_rect, Color("#262a33"), false, 2.0)

	# Golden lock plate
	var plate_y := -11.0 - lid_lift * 0.45
	draw_rect(Rect2(-7 + ox, plate_y, 14, 14), Color("#c99c3c"))
	draw_rect(Rect2(-7 + ox, plate_y, 14, 14), Color("#594010"), false, 1.5)
	var keyhole_col := Color("#5cd178") if opened else Color("#1b1313")
	draw_circle(Vector2(ox, plate_y + 5), 2.5, keyhole_col)
	draw_rect(Rect2(-1.2 + ox, plate_y + 5, 2.4, 5), keyhole_col)
