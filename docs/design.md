# Chronos Design System

Chronos uses a restrained, high-density dark developer-tool aesthetic inspired by native debuggers, protocol analyzers, and IDEs.

## Color Tokens

| Token | Value | Usage |
| --- | --- | --- |
| `--bg` | `#1e1f22` | Primary editor & table surface |
| `--panel` | `#26282b` | Activity bar, sidebars, detail panes, status bar |
| `--panel-2` | `#2b2d31` | Toolbars, hover states, buttons |
| `--border` | `#393b40` | 1px structural dividers and inputs |
| `--text` | `#d4d6da` | Primary readable text |
| `--muted` | `#8b8f96` | Secondary labels, timestamps, metadata |
| `--accent` | `#4f8fd6` | Active tab indicator, primary actions, timeline bar |
| `--sel` | `#2f4a6b` | Selected table/list row |
| `--ok` | `#6aab73` | Listening/complete/added states |
| `--warn` | `#d0a14a` | Active recording, warnings, modified values |
| `--err` | `#d16969` | Errors, unbound adapter, removed values |

## Typography & Layout

- **UI font**: `"Segoe UI", system-ui, -apple-system, sans-serif` at `12.5px`.
- **Monospace font**: `"Cascadia Mono", "Consolas", ui-monospace, monospace` at `12px` for sequence numbers, timestamps, event names, JSON payloads, and commands.
- **Corner radius**: `2px` (`<= 3px` everywhere).
- **Borders & depth**: `1px solid var(--border)`, flat surfaces, no drop shadows, no gradients, no glassmorphism, and no decorative animations beyond `80ms` hover transitions.
- **Density**: `40px` activity bar, `260px` resizable recordings sidebar, `22px` virtualized timeline rows, `22px` status bar.
