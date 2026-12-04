extends Node2D

var time_sec := 0.0
var torch_positions := [
	Vector2(130, 82),
	Vector2(420, 82),
	Vector2(690, 82),
	Vector2(130, 476),
	Vector2(480, 476),
]

func _process(delta: float) -> void:
	time_sec += delta
	queue_redraw()

func _draw() -> void:
	# Outer dark abyss
	draw_rect(Rect2(0, 0, 960, 560), Color("#0b0c10"))

	# Dungeon stone walls (beveled outer frame)
	draw_rect(Rect2(44, 62, 872, 434), Color("#252830"))
	draw_rect(Rect2(56, 74, 848, 410), Color("#17191f"))

	# Stone floor tiles (subtle variation)
	var tile := 48
	for tx in range(18):
		for ty in range(9):
			var px := 56 + tx * tile
			var py := 74 + ty * tile
			var w := mini(tile, 904 - px)
			var h := mini(tile, 484 - py)
			if w <= 0 or h <= 0:
				continue
			var shade := ((tx * 7 + ty * 13) % 5) * 0.008
			var base := Color(0.11 + shade, 0.12 + shade, 0.15 + shade)
			draw_rect(Rect2(px + 1, py + 1, w - 2, h - 2), base)
			# Subtle corner highlight
			draw_line(Vector2(px + 2, py + 2), Vector2(px + w - 3, py + 2), Color(1, 1, 1, 0.03), 1.0)

	# Wall brick lines
	for bx in range(56, 904, 48):
		draw_line(Vector2(bx, 62), Vector2(bx, 74), Color("#121318"), 2.0)
		draw_line(Vector2(bx, 484), Vector2(bx, 496), Color("#121318"), 2.0)
	for by in range(74, 484, 42):
		draw_line(Vector2(44, by), Vector2(56, by), Color("#121318"), 2.0)
		draw_line(Vector2(904, by), Vector2(916, by), Color("#121318"), 2.0)

	# Ornate crimson & gold runner carpet leading to the chest
	draw_rect(Rect2(130, 240, 290, 78), Color("#461b22"))
	draw_rect(Rect2(134, 244, 282, 70), Color("#5c232c"))
	draw_rect(Rect2(138, 248, 274, 62), Color("#6d2a34"), false, 2.0)
	# Gold carpet border trim
	draw_rect(Rect2(134, 244, 282, 70), Color("#b5893a"), false, 1.5)

	# Stone dais under the Vault Chest
	draw_rect(Rect2(328, 224, 96, 110), Color("#262a34"))
	draw_rect(Rect2(332, 228, 88, 102), Color("#2e3340"))
	draw_rect(Rect2(328, 224, 96, 110), Color("#424857"), false, 2.0)

	# Locked Cell Alcove on the right (where the unreachable key sits)
	var cell := Rect2(688, 166, 152, 226)
	draw_rect(cell, Color("#0d0e13"))
	draw_rect(Rect2(692, 170, 144, 218), Color("#11131a"))
	# Stone pedestal inside cell
	draw_circle(Vector2(768, 279), 26.0, Color("#242832"))
	draw_circle(Vector2(768, 279), 20.0, Color("#2f3442"))
	draw_circle(Vector2(768, 279), 15.0, Color("#521d26"))

	# Top/bottom/right cell stone walls
	draw_rect(Rect2(682, 160, 164, 14), Color("#2d323e"))
	draw_rect(Rect2(682, 384, 164, 14), Color("#2d323e"))
	draw_rect(Rect2(832, 160, 14, 238), Color("#2d323e"))

	# Iron bars along the front (left) and outer edge of the cell
	for y in range(174, 384, 24):
		# Crossbar shadow & iron rod
		draw_rect(Rect2(683, y, 10, 12), Color("#3a404d"))
		draw_rect(Rect2(685, y + 1, 3, 10), Color("#6b7488"))
	draw_rect(Rect2(684, 166, 8, 226), Color("#4e5668"), false, 2.0)
	# Heavy iron gate bars across the front
	for by in range(180, 384, 28):
		draw_circle(Vector2(688, by), 5.0, Color("#5c6578"))
		draw_circle(Vector2(687, by - 1), 2.0, Color("#8b95ab"))

	# Animated shimmering golden key on the pedestal inside the cell
	var bob := sin(time_sec * 2.6) * 3.0
	var glow_alpha := 0.18 + 0.08 * sin(time_sec * 3.2)
	draw_circle(Vector2(768, 279 + bob), 24.0, Color(0.95, 0.78, 0.25, glow_alpha))
	_draw_key(Vector2(768, 279 + bob))

	# Flickering wall torches
	for tp in torch_positions:
		var flicker := 0.85 + 0.15 * sin(time_sec * 11.0 + tp.x)
		draw_circle(tp, 58.0 * flicker, Color(0.96, 0.58, 0.20, 0.07))
		draw_circle(tp, 28.0 * flicker, Color(1.0, 0.68, 0.24, 0.14))
		# Sconce
		draw_rect(Rect2(tp.x - 4, tp.y - 2, 8, 10), Color("#3e352d"))
		# Flame
		draw_circle(Vector2(tp.x, tp.y - 5), 5.5 * flicker, Color("#f28b29"))
		draw_circle(Vector2(tp.x, tp.y - 6), 3.0 * flicker, Color("#ffe380"))

func _draw_key(center: Vector2) -> void:
	var gold := Color("#ecc249")
	var shine := Color("#fff0a8")
	var dark := Color("#8c6514")
	# Drop shadow
	draw_circle(center + Vector2(-8, 4), 8.0, Color(0, 0, 0, 0.35))
	# Bow (ring)
	draw_circle(center + Vector2(-10, 0), 8.0, dark)
	draw_circle(center + Vector2(-10, 0), 6.5, gold)
	draw_circle(center + Vector2(-10, 0), 2.5, Color("#521d26"))
	# Shaft
	draw_rect(Rect2(center.x - 4, center.y - 2, 22, 4), gold)
	draw_line(Vector2(center.x - 3, center.y - 1.5), Vector2(center.x + 17, center.y - 1.5), shine, 1.0)
	# Teeth
	draw_rect(Rect2(center.x + 9, center.y + 2, 3, 6), gold)
	draw_rect(Rect2(center.x + 14, center.y + 2, 3, 8), gold)
