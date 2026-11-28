#!/usr/bin/env python3
"""
fetch_locker.py — export your own Fortnite locker to cosmetics.json

How it works:
  1. You log in at Epic in your browser and copy a one-time "access secret"
     (an authorizationCode).
  2. This script exchanges it for a token IN MEMORY, reads your locker, then
     REVOKES the token immediately. Nothing is stored.
  3. It writes cosmetics.json (every owned cosmetic + names, rarity, images).

IMPORTANT / use at your own risk:
  - This uses Epic's undocumented game-client endpoints. That is against Epic's
    Terms of Service and can change without notice.
  - The access secret grants FULL access to your Epic account for ~5 minutes.
    Only paste it into this script on your own machine. Never share it.
  - Cosmetic names/images come from fortnite-api.com (unofficial community API).

Requires: Python 3.8+ (standard library only).
"""

import base64, json, sys, time, urllib.request, urllib.parse, urllib.error

# Public, well-known Fortnite (iOS) game-client credentials. Not secret.
CLIENT_ID = "3f69e56c7649492c8cc29f1af08a8a12"
CLIENT_SECRET = "b51ee9cb12234f50a69efa67ef53812e"
BASIC = base64.b64encode(f"{CLIENT_ID}:{CLIENT_SECRET}".encode()).decode()

LOGIN_URL = (
    "https://www.epicgames.com/id/api/redirect"
    f"?clientId={CLIENT_ID}&responseType=code"
)
TOKEN_URL = "https://account-public-service-prod.ol.epicgames.com/account/api/oauth/token"
KILL_URL = "https://account-public-service-prod.ol.epicgames.com/account/api/oauth/sessions/kill/{}"
PROFILE_URL = (
    "https://fortnite-public-service-prod11.ol.epicgames.com"
    "/fortnite/api/game/v2/profile/{}/client/QueryProfile?profileId=athena&rvn=-1"
)
CATALOG_URL = "https://fortnite-api.com/v2/cosmetics/br"

# athena templateId prefixes that are NOT real cosmetics
SKIP_PREFIXES = {
    "AthenaSeasonalXP", "AthenaSeasonalBP", "AthenaRewardGraph",
    "AthenaRewardEventGraph", "AthenaCosmeticVariantToken",
    "AthenaChallengeBundle", "AthenaChallengeBundleSchedule",
    "AthenaQuest", "AthenaDailyQuest", "AthenaAccolades",
    "AthenaSeason",  # battle/music/OG pass progression records, not cosmetics
}


def _req(url, data=None, headers=None, method=None):
    r = urllib.request.Request(url, data=data, headers=headers or {}, method=method)
    try:
        with urllib.request.urlopen(r, timeout=60) as resp:
            body = resp.read()
            return json.loads(body) if body else None
    except urllib.error.HTTPError as e:
        detail = e.read().decode(errors="replace")[:400]
        sys.exit(f"\n[error] HTTP {e.code} on {url.split('?')[0]}\n{detail}\n")


def get_token(code):
    data = urllib.parse.urlencode({"grant_type": "authorization_code", "code": code}).encode()
    headers = {"Authorization": "basic " + BASIC,
               "Content-Type": "application/x-www-form-urlencoded"}
    return _req(TOKEN_URL, data=data, headers=headers)


def query_locker(account_id, access_token):
    url = PROFILE_URL.format(account_id)
    headers = {"Authorization": "bearer " + access_token,
               "Content-Type": "application/json"}
    return _req(url, data=b"{}", headers=headers)


def revoke(access_token):
    try:
        _req(KILL_URL.format(access_token),
             headers={"Authorization": "bearer " + access_token}, method="DELETE")
        return True
    except SystemExit:
        return False


def main():
    print(__doc__)
    print("Step 1. Make sure you are logged in to Epic in your browser, then open:\n")
    print("   " + LOGIN_URL + "\n")
    print("   The page shows some JSON. Copy the value of \"authorizationCode\".")
    print("   (It is a 32-character code and expires after about 5 minutes.)\n")

    code = input("Step 2. Paste your access secret (authorizationCode): ").strip().strip('"')
    if not code:
        sys.exit("No code entered.")

    print("\nExchanging code for a token...")
    tok = get_token(code)
    access, account_id = tok["access_token"], tok["account_id"]
    name = tok.get("displayName", "")
    print(f"Signed in as {name or account_id}.")

    try:
        print("Reading your locker...")
        prof = query_locker(account_id, access)
    finally:
        print("Revoking token..." , "ok" if revoke(access) else "FAILED (token will expire on its own)")

    items_raw = prof["profileChanges"][0]["profile"]["items"]
    owned = []
    for v in items_raw.values():
        t = v.get("templateId", "")
        if not t.startswith("Athena") or ":" not in t:
            continue
        prefix = t.split(":", 1)[0]
        if prefix in SKIP_PREFIXES:
            continue
        owned.append(t)

    print(f"Owned cosmetic items: {len(owned)}. Fetching the cosmetics catalog...")
    catalog = _req(CATALOG_URL)["data"]
    by_id = {c["id"].lower(): c for c in catalog}

    items, counts, unmatched = [], {}, 0
    for t in owned:
        template_id = t.split(":", 1)[1]
        c = by_id.get(template_id.lower())
        if c:
            typ = c["type"]["value"]
            imgs = c.get("images") or {}
            intro = c.get("introduction") or {}
            ch, se = intro.get("chapter"), intro.get("season")
            season = f"Chapter {ch} Season {se}" if ch and se else (intro.get("text") or "").strip()
            items.append({
                "id": t,
                "template_id": template_id,
                "type": typ,
                "name": c.get("name", ""),
                "rarity": (c.get("rarity") or {}).get("value", ""),
                "added": c.get("added"),
                "season": season,
                "season_num": intro.get("backendValue"),
                "images": {
                    "icon": imgs.get("icon"),
                    "smallIcon": imgs.get("smallIcon"),
                    "featured": imgs.get("featured"),
                },
            })
        else:
            typ = "unknown"
            items.append({"id": t, "template_id": template_id, "type": typ,
                          "name": "", "rarity": "", "added": None,
                          "season": "", "season_num": None, "images": {}})
            unmatched += 1
        counts[typ] = counts.get(typ, 0) + 1

    items.sort(key=lambda i: (i["type"], i["name"].lower()))
    out = {
        "account_id": account_id,
        "display_name": name,
        "fetched_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "total": len(items),
        "counts": dict(sorted(counts.items())),
        "items": items,
    }
    with open("cosmetics.json", "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, indent=2)

    print(f"\nWrote cosmetics.json  ({len(items)} items, {unmatched} not in catalog).")
    print("Done. The access secret is no longer valid.")


if __name__ == "__main__":
    main()
