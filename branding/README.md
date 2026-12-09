# Branding – Diktino

## Concept
White speech bubble with a sound wave on a violet rounded square: "speak, and the text appears".
Simple, bold shapes without lettering, so the symbol stays readable at 16 px.
For 16/24/32 px there is a simplified variant (`icon-small.svg`: thicker shapes, three bars).

## Colours
| Role | Hex |
| --- | --- |
| Gradient top-left | `#8B5CF6` |
| Gradient bottom-right | `#4F46E5` |
| Symbol | `#FFFFFF` |
| Wave | `#7C3AED` → `#4338CA` |
| Tray (dark, for light task bars) | `#1F1F1F` |

## Files
| File | Use |
| --- | --- |
| `icon.svg` | Master (1024 viewBox), source for all sizes from 48 px |
| `icon-small.svg` | Simplified variant for 16, 24 and 32 px |
| `icon-<size>.png` | PNGs 16–1024 px |
| `tray.svg`, `tray-dark.svg` + PNG/ICO | Tray symbol, white or dark on transparent |
| `tauri-icons/` | Full Tauri set (same names as `frontend/src-tauri/icons/`) |
| `web/` | `icon_128x128.png`, `logo.png` (word mark 845×295), `logo-collapsed.png` → `frontend/public/`; `favicon.ico` → `frontend/src/app/` |
| `preview.png` | Preview of all sizes |

Regenerate: edit the SVGs, then run `python3 export.py` and `python3 export_web.py` (needs `cairosvg` and `Pillow`).
