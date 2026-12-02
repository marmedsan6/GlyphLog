"""Compara el catálogo y el tiempo de juego frente a cuatro proveedores locales."""

import asyncio
import json
import os
import re
import sys
import time
from collections import Counter
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Lock
from typing import Any
from urllib.parse import parse_qs, urlsplit
from uuid import uuid4

import asyncpg
import httpx
from collection_parity import Probe
from entries_parity import Fixture, Target, access_token, device_state, with_fixture

SEARCH = "/api/v1/external/search"
PLAYTIME = "/api/v1/external/games/playtime"
FAKE = "http://127.0.0.1:18454"
COVER = "https://example.invalid/catalog.png"


class CatalogFixture(BaseHTTPRequestHandler):
    requests: Counter[str] = Counter()
    lock = Lock()

    def log_message(self, _format: str, *args: Any) -> None:
        pass

    def record(self, name: str) -> int:
        with self.lock:
            self.requests[name] += 1
            return self.requests[name]

    def reply(
        self, body: Any, status: int = 200, retry_after: str | None = None
    ) -> None:
        raw = body.encode() if isinstance(body, str) else json.dumps(body).encode()
        try:
            self.send_response(status)
            self.send_header("Content-Type", "text/html" if isinstance(body, str) else "application/json")
            self.send_header("Content-Length", str(len(raw)))
            if retry_after is not None:
                self.send_header("Retry-After", retry_after)
            self.end_headers()
            self.wfile.write(raw)
        except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError):
            pass

    def do_GET(self) -> None:
        url = urlsplit(self.path)
        path = re.sub(r"/+", "/", url.path)
        if path == "/requests":
            with self.lock:
                requests = dict(self.requests)
                self.requests.clear()
            self.reply(requests)
            return
        if not path.startswith("/hltb/"):
            self.reply({}, 404)
            return
        self.record(path)
        if not self.headers.get("User-Agent") or "/hltb/" not in self.headers.get("Referer", ""):
            self.reply({}, 400)
        elif path == "/hltb/":
            self.reply("<script src='/_app-first.js'></script><script src='/catalog.js'></script>")
        elif path == "/hltb/_app-first.js":
            self.reply("fetch('/api/find/init', {method:'GET'})")
        elif path == "/hltb/catalog.js":
            self.reply("fetch('/api/find/v2', {method:'POST'})")
        elif path == "/hltb/api/find/init" and parse_qs(url.query).get("t", [""])[0].isdigit():
            self.reply({"token": "fixture-token", "hpKey": "challenge", "hpVal": "fixture-value"})
        else:
            self.reply({}, 404)

    def do_POST(self) -> None:
        url = urlsplit(self.path)
        body = self.rfile.read(int(self.headers.get("Content-Length", "0"))).decode()
        if url.path == "/anilist":
            self.anilist(json.loads(body))
        elif url.path == "/oauth2/token":
            self.record("twitch")
            if parse_qs(url.query) != {
                "client_id": ["fixture-id"], "client_secret": ["fixture-secret"],
                "grant_type": ["client_credentials"],
            }:
                self.reply({}, 401)
                return
            self.reply({"access_token": "fixture-access", "expires_in": "7200"})
        elif url.path == "/igdb/games":
            self.igdb(body)
        elif url.path == "/hltb/api/find":
            self.hltb(json.loads(body))
        else:
            self.reply({}, 404)

    def anilist(self, body: dict[str, Any]) -> None:
        query, kind = body["variables"]["search"], body["variables"].get("type")
        count = self.record(f"anilist:{kind or 'all'}:{query}")
        if "perPage: 5" not in body["query"] or "sort: SEARCH_MATCH" not in body["query"]:
            self.reply({}, 400)
            return
        if query == "Fixture HTTP":
            self.reply({}, 400)
            return
        if query == "Fixture GraphQL":
            self.reply({"errors": [{"message": "fixture"}]})
            return
        if query == "Fixture No Data":
            self.reply({})
            return
        if query == "Fixture Retry" and count == 1:
            self.reply({}, 429, retry_after="0.75")
            return
        if query == "Fixture Timeout" and count == 1:
            time.sleep(5.5)

        anime: list[dict[str, Any]] = []
        manga: list[dict[str, Any]] = []
        if query in ("Fixture Mix", "Fixture HTTP", "Fixture Retry", "Fixture Timeout"):
            anime = [
                {"title": {"english": "", "romaji": "zeta"}, "episodes": 0},
                {"title": {"english": "Alpha"}, "episodes": 12, "seasonYear": 2006,
                 "genres": ["Drama"], "coverImage": {"large": COVER}},
            ]
            manga = [{"title": {"romaji": "alpha"}, "chapters": 51, "startDate": {"year": 2001}}]
        if query == "Fixture Malformed":
            anime = [{"title": {"english": "Valid"}}, {"title": None}]
        if query == "Import anime" or query.startswith("Fixture de colección "):
            media = {"title": {"english": query}, "genres": [" Drama ", "drama", "Acción"],
                     "coverImage": {"large": COVER}}
            anime, manga = [media], [media]
        if not kind:
            data = {"anime": {"media": anime}, "manga": {"media": manga}}
        else:
            data = {"Page": {"media": anime if kind == "ANIME" else manga}}
        response = {"data": data}
        if query == "Fixture Mix":
            response["errors"] = [{"message": "fixture con datos"}]
        self.reply(response)

    def igdb(self, body: str) -> None:
        match = re.fullmatch(
            r'fields name,slug,first_release_date,genres.name,cover.image_id; '
            r'search "([^"]*)"; limit 5; where version_parent = null;', body, re.DOTALL,
        )
        if (match is None or self.headers.get("Client-ID") != "fixture-id"
                or self.headers.get("Authorization") != "Bearer fixture-access"):
            self.record("igdb:invalid")
            self.reply({}, 400)
            return
        query = match[1]
        self.record(f"igdb:{query}")
        if query == "Fixture Igdb Timeout":
            time.sleep(5.5)
            self.reply([])
        elif query in ("Fixture Mix", "Fixture HTTP", "Fixture Malformed", "Import game"):
            title = "ALPHA" if query != "Import game" else query
            self.reply([{"name": title, "slug": "fixture-game", "first_release_date": 946684800,
                         "genres": [{"name": "RPG"}, {"name": ""}], "cover": {"image_id": "fixture"}}])
        else:
            self.reply([])

    def hltb(self, payload: dict[str, Any]) -> None:
        title = " ".join(payload["searchTerms"])
        self.record(f"hltb:{title}")
        if (self.headers.get("x-auth-token") != "fixture-token"
                or self.headers.get("x-hp-key") != "challenge"
                or self.headers.get("x-hp-val") != "fixture-value"
                or not self.headers.get("Origin", "").endswith("/hltb/")
                or payload.get("challenge") != "fixture-value"
                or payload.get("searchType") != "games" or payload.get("searchPage") != 1
                or payload.get("size") != 20 or payload.get("useCache") is not True
                or payload["searchOptions"]["games"]["rangeCategory"] != "main"):
            self.reply({}, 400)
        elif title == "Fixture Game 3":
            self.reply({"data": [
                {"game_name": "Fixture Game 2", "comp_main": 7200},
                {"game_name": "Other", "game_alias": title, "comp_main": 4050},
                {"game_name": title, "comp_main": 3600},
            ]})
        elif title == "Broken Game":
            self.reply({}, 503)
        else:
            self.reply({"data": []})


async def exercise(
    client: httpx.AsyncClient, db: asyncpg.Connection, fixture: Fixture, secret: str,
) -> dict[str, Any]:
    client.timeout = httpx.Timeout(25)
    async with httpx.AsyncClient(base_url=FAKE) as provider:
        await provider.get("/requests")
        probe = Probe(client, access_token(secret, fixture.id("owner")))

        async def search(label: str, query: str, kind: str | None = None) -> list:
            params = {"q": query}
            if kind is not None:
                params["type"] = kind
            body = await probe.request(label, "GET", SEARCH, 200, params=params)
            return body["results"]

        async def playtime(label: str, title: str) -> dict:
            return await probe.request(label, "GET", PLAYTIME, 200, params={"title": title})

        for path, query in ((SEARCH, "q"), (PLAYTIME, "title")):
            await probe.request(path + " sin auth", "GET", path, 401, anonymous=True)
            await probe.request(path + " requerido", "GET", path, 422)
            actual = await probe.request(path + " vacío", "GET", path, 400, params={query: " \t "})
            assert actual == {"detail": (
                "La consulta de búsqueda debe tener al menos 3 caracteres" if path == SEARCH
                else "El título del juego es obligatorio"
            )}
            for state in ("expired", "pending", "revoked"):
                await probe.request(path + state, "GET", path, 401, token=fixture.token(state))
        invalid = await probe.request("422 acumulado", "GET", SEARCH, 422, params={"type": "ANIME"})
        assert invalid == {"detail": "Field required; Input should be 'anime', 'manga' or 'game'"}
        await probe.request("422 antes de 400", "GET", SEARCH, 422, params={"type": "", "q": "éå"})
        await probe.request("Unicode corto", "GET", SEARCH, 400, params={"q": "éå"})

        # nextval no se revierte. Comprueba el UPDATE aunque get_db cierre sin confirmar.
        await db.execute("""
            CREATE SEQUENCE external_device_update_count;
            CREATE FUNCTION external_device_update_probe() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN
                PERFORM nextval('external_device_update_count');
                RETURN NEW;
            END $$;
            CREATE TRIGGER external_device_update_probe AFTER UPDATE ON device_tokens
            FOR EACH ROW WHEN (NEW.last_used_at IS NOT NULL AND NEW.expires_at
                BETWEEN now() + interval '89 days' AND now() + interval '91 days')
            EXECUTE FUNCTION external_device_update_probe();
        """)
        try:
            for path, params in ((SEARCH, {"q": "Fixture Device"}), (PLAYTIME, {"title": "Device Game"})):
                await probe.request(path + " device", "GET", path, 200,
                                    token=fixture.token("active"), params=params)
            assert await db.fetchval("SELECT last_value FROM external_device_update_count") == 2
            assert await device_state(db, fixture) == {"touched": False, "renewed": False}
            probe.snapshots["UPDATE de dispositivo revertido"] = 2
        finally:
            await db.execute("""
                DROP TRIGGER external_device_update_probe ON device_tokens;
                DROP FUNCTION external_device_update_probe();
                DROP SEQUENCE external_device_update_count;
            """)

        combined = await search("mezcla, orden y empates", " Fixture Mix ")
        assert [(item["title"], item["type"], item["progress_total"]) for item in combined] == [
            ("Alpha", "anime", "12"), ("alpha", "manga", "51"),
            ("ALPHA", "game", None), ("zeta", "anime", None),
        ]
        assert combined[2]["year"] == 2000 and combined[2]["genres"] == ["RPG"]
        assert combined[0]["cover_image"] == COVER and combined[1]["year"] == 2001
        assert await search("caché positiva normalizada", "fixture mix") == combined
        for kind in ("anime", "manga", "game"):
            assert await search(f"filtro {kind}", "Fixture Mix", kind) == [
                item for item in combined if item["type"] == kind
            ]

        for case in ("Fixture HTTP", "Fixture Malformed"):
            first = await search(case + " parcial", case)
            assert len(first) == 1 and first[0]["source"] == "IGDB"
            assert await search(case + " caché negativa", case.lower()) == []
        for case in ("Fixture Empty", "Fixture No Data", "Fixture GraphQL"):
            assert await search(case, case, "anime") == []
            assert await search(case + " caché", case.lower(), "anime") == []

        started = time.monotonic()
        assert len(await search("429 reintentado", "Fixture Retry", "anime")) == 2
        assert time.monotonic() - started >= 0.75
        assert len(await search("timeout reintentado", "Fixture Timeout", "anime")) == 2
        assert await search("timeout IGDB", "Fixture Igdb Timeout", "game") == []
        assert await search("timeout IGDB cacheado", "fixture igdb timeout", "game") == []
        assert await search("comilla literal", 'Fixture "Quote"', "game") == []

        hours = await playtime("HLTB descubrimiento y alias", " Fixture Game 3 ")
        assert hours == {"title": "Fixture Game 3", "playtime_hours": "1.12"}
        assert await playtime("HLTB conserva primer título", "fixture game 3") == hours
        for title in ("Empty Game", "Broken Game"):
            empty = {"title": title, "playtime_hours": None}
            assert await playtime(title, title) == empty
            assert await playtime(title + " caché", title.lower()) == empty

        counts = (await provider.get("/requests")).json()
        expected = {
            "anilist:all:Fixture Mix": 1, "anilist:ANIME:Fixture Mix": 1,
            "anilist:MANGA:Fixture Mix": 1, "igdb:Fixture Mix": 2,
            "anilist:all:Fixture HTTP": 1, "igdb:Fixture HTTP": 1,
            "anilist:all:Fixture Malformed": 1, "igdb:Fixture Malformed": 1,
            "anilist:ANIME:Fixture Empty": 1, "anilist:ANIME:Fixture No Data": 1,
            "anilist:ANIME:Fixture GraphQL": 1, "anilist:ANIME:Fixture Retry": 2,
            "anilist:ANIME:Fixture Timeout": 2, "igdb:Fixture Igdb Timeout": 1,
            "igdb:invalid": 1, "anilist:all:Fixture Device": 1, "igdb:Fixture Device": 1,
            "/hltb/": 8, "/hltb/_app-first.js": 8, "/hltb/catalog.js": 4,
            "/hltb/api/find/init": 4, "hltb:Device Game": 1,
            "hltb:Fixture Game 3": 1, "hltb:Empty Game": 1, "hltb:Broken Game": 1,
        }
        assert {key: counts.get(key) for key in expected} == expected, counts
        # La regresión de colección/import puede haber calentado el token global.
        assert counts.get("twitch", 0) <= 1
        probe.snapshots["Tráfico de proveedores"] = expected
        return probe.snapshots


async def main() -> None:
    secret = os.environ["GLYPHLOG_PARITY_SECRET"]
    targets = [
        Target("http://127.0.0.1:18451", os.environ["GLYPHLOG_PARITY_PYTHON_DSN"]),
        Target("http://127.0.0.1:18452", os.environ["GLYPHLOG_PARITY_RUST_DSN"]),
    ]
    fixture = Fixture(uuid4(), 0)
    snapshots = []
    for target in targets:
        async def run(client: httpx.AsyncClient, db: asyncpg.Connection) -> dict[str, Any]:
            return await exercise(client, db, fixture, secret)
        snapshots.append(await with_fixture(target, fixture, run))
    assert snapshots[0] == snapshots[1], {
        key: (value, snapshots[1].get(key)) for key, value in snapshots[0].items()
        if value != snapshots[1].get(key)
    }
    print(f"{len(snapshots[0])} comprobaciones de búsqueda externa: HTTP, proveedores y PostgreSQL")


if __name__ == "__main__":
    if sys.argv[1:] == ["--serve"]:
        ThreadingHTTPServer(("0.0.0.0", 18454), CatalogFixture).serve_forever()
    else:
        asyncio.run(main())
