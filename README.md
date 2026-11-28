# FN Locker Display

Export your own Fortnite locker to JSON and browse it in a fast, native desktop
gallery — grouped by type, filterable by rarity and season, sortable by release date.

The project has two parts:

| Part | What it does |
|------|--------------|
| **`fetch_locker.py`** | Logs you in to Epic, reads your locker, writes `cosmetics.json`. Standard-library Python, no installs. |
| **Rust app** (`src/`) | A native [egui](https://github.com/emilk/egui) gallery that reads `cosmetics.json` and displays it. Row-virtualized, so 2,000+ items stay smooth. |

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

## 2. Browse it → the gallery

```bash
cargo run --release
```

Run it from the folder that holds `cosmetics.json` (or pass a path:
`cargo run --release -- path/to/cosmetics.json`).

Features:

- **Virtualized grid** — only on-screen rows request their images (fetched async and
  cached), so it opens instantly even with thousands of items.
- **Filters** — type chips, rarity, and season; plus live search. They all combine.
- **Sort** — Type, Name, Rarity, Newest, Oldest (by release date).
- Rarity-colored cards; a soft gray placeholder shows until each image loads.

---

## Requirements

- **Python 3.8+** (standard library only) for the exporter.
- **Rust** (stable) for the gallery: <https://rustup.rs>.

## Important notes

- **This uses Epic's undocumented game-client endpoints.** That is against Epic's Terms
  of Service and can change without notice. Use at your own risk.
- **The access code / token grant full access to your Epic account.** `fetch_locker.py`
  runs entirely on your machine, keeps the token in memory for a single request, and
  revokes it immediately — nothing is stored. Never paste your code into any website or
  share it. Do **not** turn this into a hosted "paste your login" service; that would be
  credential harvesting.
- **Your `cosmetics.json` is personal** (it contains your account ID, display name, and
  item list). It is listed in `.gitignore` and should never be committed.
- Cosmetic names, rarities, images, and release dates come from
  [fortnite-api.com](https://fortnite-api.com) — an unofficial community API. Thanks to them.

## License

MIT — see [LICENSE](LICENSE).

Not affiliated with Epic Games. "Fortnite" is a trademark of Epic Games, Inc.
