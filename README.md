# FN Locker Display

Export your own Fortnite locker to JSON, browse it in a fast native desktop app, and
turn any category into shareable locker images.

The project has two parts:

| Part | What it does |
|------|--------------|
| **`fetch_locker.py`** | Logs you in to Epic, reads your locker, writes `cosmetics.json`. Standard-library Python, no installs. |
| **Rust app** (`src/`) | A native [egui](https://github.com/emilk/egui) app that reads `cosmetics.json`: browse, filter and search your locker, and export it as images. |

---

## 1. Export your locker → `cosmetics.json`

```bash
python fetch_locker.py
```

It prints an Epic login URL. While signed in to Epic in your browser, open that URL,
copy the one-time `authorizationCode` it shows, and paste it when prompted. The script
exchanges it for a token **in memory**, reads your locker, **revokes the token
immediately**, and writes `cosmetics.json` next to itself.

Each item looks like:

```json
{
  "id": "AthenaCharacter:cid_028_athena_commando_f",
  "template_id": "cid_028_athena_commando_f",
  "type": "outfit",
  "name": "Ghoul Trooper",
  "rarity": "epic",
  "added": "2018-10-24T00:00:00Z",
  "season": "Chapter 1 Season 1",
  "season_num": 1,
  "images": { "icon": "https://…", "smallIcon": "https://…", "featured": "https://…" }
}
```

## 2. Browse it → the app

```bash
cargo run --release
```

Run it from the folder that holds `cosmetics.json` (or pass a path:
`cargo run --release -- path/to/cosmetics.json`).

**Views** (the icon rail on the left):

- **Overview**: how many cosmetics you have of each type, and your most recently
  added items. Click a type to jump to it.
- **Locker**: category tabs across the top, then a grid of rarity-colored tiles.
  Click a tile to open the details panel (large image, rarity, type, season, date
  added, ID, **Copy ID** and **Open image**). Close it with ✕ or Esc.
- **List**: the same cosmetics as a compact table; click a column header to sort.

**Filters and sorting**: category tabs, rarity, season and search (name or ID) all
combine. Sort by type, name, rarity, newest or oldest.

**Rarity order**, used for sorting, filters and exports:

1. Series: Crew, Gaming Legends, Icon Series, DC, Marvel, Star Wars, Frozen, Lava,
   Dark, Shadow, Slurp, Golden
2. Rarities: Mythic, Legendary, Epic, Rare, Uncommon, Common
3. Brand collabs: Adidas through Tesla

**Window**: the app is borderless. Drag the top bar to move it, double-click it to
maximize, and use the resize grip in the bottom-right corner.

**Performance**: only the tiles on screen load their images, so thousands of items
stay smooth. Icons you've scrolled away from are released from memory after 30
seconds and reload when you come back.

## 3. Export locker images

Click **Export images** in the toolbar. It exports whatever the main window is
showing: the current tab plus any rarity, season or search filter.

The export opens in its own window, which you can drag anywhere, even onto another
monitor:

- **Per image**: how many cosmetics go in one image (default 100). Larger sets are
  split into several images.
- **Order by rarity**: in-game locker order (on by default).
- **Footer**: the date and locker name at the bottom of each image.
- **Preview** every image before saving. Scroll to zoom, drag to pan, double-click
  to fit; **Fit**, **1:1** and zoom buttons are in the top-right corner.
- **Save N images**, or hover it and choose **Save current** to save only the image
  you're looking at.

Images are saved to `exports/<category>-<date>/`. Icons are cached in `cache/icons/`,
so later exports are much faster.

**From the command line**, without opening the app:

```bash
fn_locker_display --export <type|all> [--per N] [--json path/to/cosmetics.json] [--no-footer]
```

`<type>` is a key such as `outfit`, `backpack`, `pickaxe`, `glider`, `emote`,
`contrail`, `wrap`, `loadingscreen`, `music`, `spray`, `emoji` or `toy`.
For example:

```bash
cargo run --release -- --export pickaxe --per 50
```

---

## Requirements

- **Python 3.8+** (standard library only) for the exporter.
- **Rust** (stable) for the app: <https://rustup.rs>. Windows, macOS and Linux.
- An internet connection the first time icons are loaded.

## Important notes

- **This uses Epic's undocumented game-client endpoints.** That is against Epic's Terms
  of Service and can change without notice. Use at your own risk.
- **The access code / token grant full access to your Epic account.** `fetch_locker.py`
  runs entirely on your machine, keeps the token in memory for a single request, and
  revokes it immediately. Nothing is stored. Never paste your code into any website or
  share it. Do **not** turn this into a hosted "paste your login" service; that would be
  credential harvesting.
- **Your `cosmetics.json` is personal** (it contains your account ID, display name, and
  item list). It is listed in `.gitignore` and should never be committed. So are the
  generated `exports/` and `cache/` folders.

## Credits

- Cosmetic names, rarities, images and release dates come from
  [fortnite-api.com](https://fortnite-api.com), an unofficial community API.
- Icons are from [Lucide](https://lucide.dev) (ISC license, see
  [assets/LUCIDE-LICENSE.txt](assets/LUCIDE-LICENSE.txt)).

## License

MIT, see [LICENSE](LICENSE).

Not affiliated with Epic Games. "Fortnite" is a trademark of Epic Games, Inc.
