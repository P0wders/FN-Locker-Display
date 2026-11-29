<p align="center"><img src="assets/icon.png" width="96" alt="FN Locker Display logo"></p>

# FN Locker Display

Export your own Fortnite locker to JSON, browse it in a fast native desktop app, and
turn any category into shareable locker images.

The project has two parts:

| Part | What it does |
|------|--------------|
| **`fetch_locker.py`** | Logs you in to Epic, reads your locker, writes `cosmetics.json`. Standard-library Python, no installs. |
| **Rust app** (`src/`) | A native [egui](https://github.com/emilk/egui) app that reads `cosmetics.json`: browse, filter and search your locker, and export it as images. |

## Screenshots

![Home: banner, stats, recently added and categories](docs/screenshots/home.png)

| | |
|---|---|
| ![Locker grid with the details panel](docs/screenshots/locker.png) | ![Filters menu with fortnite.gg-style rarity buttons](docs/screenshots/filters.png) |
| **Locker**: rarity tiles and the details panel | **Filters**: rarities, series and brands, season, favorites |
| ![List view](docs/screenshots/list.png) | ![Seasons view](docs/screenshots/seasons.png) |
| **List**: sortable table | **Seasons**: your locker by chapter and season |

![Export window: options and live preview of the locker images](docs/screenshots/export.png)

**Locker images**: pick a category and options, preview every image, save them as PNG.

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

The built program is `target/release/FNLockerDisplay.exe` (on Windows). You can copy it
next to your `cosmetics.json` and run it from there.

By default it reads `cosmetics.json` from the folder it runs in. To use a file
somewhere else, go to **Settings › Locker file**, choose **Custom file** and
**Browse…** to it (the choice is remembered), or pass a path on the command line:
`cargo run --release -- path/to/cosmetics.json`. If no locker is found at start,
the app offers **Choose file…** right away.

The look follows [Fortnite Porting](https://github.com/h4lfheart/FortnitePorting): a
grouped sidebar on the left, a category list, a toolbar, a grid of rarity tiles and
a details panel.

**Sidebar**

- **Home**: a banner with your newest items, stats (total, series items, added
  this year, biggest season), **Recently Added** and every category with its count.
- **Locker**: categories on the left, then the tile grid. Click a tile to open the
  details panel (large image, series, type, season, date added, ID, **Same season**
  items, **Save Icon**, **Copy ID**, **Open image**). Click the tile again or press
  Esc to close it. Double-click a tile to open its full image.
- **List**: the same cosmetics as a table; click a column header to sort, click it
  again to flip the direction.
- **Seasons**: your locker grouped by chapter and season. Click a season to see it
  in the locker.
- **Favorites**: right-click any tile (or use the heart in the details panel or
  list) to add it.
- **Locker Images**: opens the export window (see below).
- **Settings**: accent colour, tile size, names under tiles, which locker file to
  read (Default or a Custom file), reload it, clear favorites or the icon cache.

**Toolbar**: random cosmetic, sort direction, sort (Rarity, Name, Date Added,
Season, Type), **Filters** (any mix of rarities/series/brands, a season, favorites
only), search by name or ID (**Ctrl+F**), and a regex toggle for the search.

**Rarity order**, used for sorting, filters and exports:

1. Series: Crew, Gaming Legends, Icon Series, DC, Marvel, Star Wars, Frozen, Lava,
   Dark, Shadow, Slurp, Golden
2. Rarities: Mythic, Legendary, Epic, Rare, Uncommon, Common
3. Brand collabs: Adidas through Tesla

**Window**: the app is borderless, with rounded corners on Windows 11. Drag the top bar to move it, double-click it to
maximize, and use the resize grip in the bottom-right corner.

**Performance**: only the tiles on screen load their images, so thousands of items
stay smooth. Icons you've scrolled away from are released from memory after 30
seconds and reload when you come back.

**Settings file**: your settings and favorites are saved to `fnld-settings.json`
next to `cosmetics.json` (it's in `.gitignore`).

## 3. Export locker images

Click **Locker Images** in the sidebar (or **Export Images** under the categories).
It exports whatever the main window is showing: the current category plus any
filter or search.

The export opens in its own window, which you can drag anywhere, even onto another
monitor:

- **Per image**: how many cosmetics go in one image (slider, or 25 / 50 / 100 / 200
  / All). Larger sets are split into several images.
- **Order by rarity**: in-game locker order (on by default).
- **Show names**, **Footer** (date + app name) and **Transparent background**.
- **Icon style**, after FModel's icon styles: **Default** (rarity glow with a name
  band), **Flat** (two-tone), **Cataba** (dark band with a rarity line) or **No
  Background**. Each option previews with one of your own items.
- **Preview** every image before saving: scroll to zoom, drag to pan, double-click
  to fit, or use **Fit**, **1:1** and the zoom buttons. Pick a page from the strip
  at the bottom (or use ← →).
- **Save N Images**, or use the arrow next to it to save only the current image or
  open the exports folder.

Images are saved to `exports/<category>-<date>/`. Icons are cached in `cache/`, so
later exports are much faster. **Save Icon** in the details panel saves an item's
full-size icon to `exports/icons/`.

**From the command line**, without opening the app:

```bash
FNLockerDisplay --export <type|all> [--per N] [--json path/to/cosmetics.json]
                [--style default|flat|cataba|none] [--no-names] [--no-footer] [--transparent]
```

`<type>` is a key such as `outfit`, `backpack`, `pickaxe`, `glider`, `emote`,
`contrail`, `wrap`, `loadingscreen`, `music`, `spray`, `emoji` or `toy`.
For example:

```bash
cargo run --release -- --export pickaxe --per 50 --style flat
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
- Rarity background images (`assets/rarity/`) are from [fortnite.gg](https://fortnite.gg),
  used in the Filters menu and behind each cosmetic. They belong to fortnite.gg and are not
  covered by this project's MIT license.
- Icons are from [Lucide](https://lucide.dev) (ISC license, see
  [assets/LUCIDE-LICENSE.txt](assets/LUCIDE-LICENSE.txt)).
- Fonts: [Inter](https://github.com/rsms/inter) and [Anton](https://github.com/googlefonts/AntonFont),
  both under the SIL Open Font License (see [assets/INTER-LICENSE.txt](assets/INTER-LICENSE.txt)
  and [assets/ANTON-LICENSE.txt](assets/ANTON-LICENSE.txt)). The bundled Inter files have
  their private-use glyphs removed so they don't hide the Lucide icons.
- The layout is inspired by [Fortnite Porting](https://github.com/h4lfheart/FortnitePorting)
  and the export icon styles by [FModel](https://github.com/4sval/FModel).

## License

MIT, see [LICENSE](LICENSE).

Not affiliated with Epic Games. "Fortnite" is a trademark of Epic Games, Inc.
