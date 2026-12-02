"""Compare the collection contract over HTTP and disposable PostgreSQL databases."""

import argparse
import asyncio
import json
import base64
import os
from collections.abc import Mapping
from datetime import datetime
from pathlib import PurePosixPath
from typing import Any
from urllib.parse import urlsplit
from uuid import UUID, uuid4

import asyncpg
import httpx
from entries_parity import (
    Fixture,
    Target,
    access_token,
    device_state,
    events,
    with_fixture,
)

COLLECTION = "/api/v1/entries/"
PNG = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jF3sAAAAASUVORK5CYII="
)
COVER = {"cover_image": ("fixture.png", PNG, "image/png")}
BAD_COVER = {"cover_image": ("fixture.png", b"texto", "image/png")}


class Probe:
    def __init__(self, client: httpx.AsyncClient, web: str) -> None:
        self.client = client
        self.web = web
        self.snapshots: dict[str, Any] = {}
        self.generated_entries: dict[str, str] = {}

    async def request(
        self,
        label: str,
        method: str,
        path: str,
        status: int,
        *,
        token: str | None = None,
        anonymous: bool = False,
        params: Mapping[str, str | int] | None = None,
        data: Mapping[str, str] | None = None,
        files: Mapping[str, tuple[str, bytes, str]] | None = None,
        json: Any = None,
    ) -> dict[str, Any]:
        headers = {} if anonymous else {"Authorization": f"Bearer {token or self.web}"}
        response = await self.client.request(
            method,
            path,
            headers=headers,
            params=params,
            data=data,
            files=files,
            json=json,
        )
        assert response.status_code == status, (
            label,
            response.status_code,
            response.text,
        )
        if status == 204:
            assert response.content == b"", (label, response.content)
        body = {} if status == 204 else response.json()
        self.snapshots[label] = [status, response.headers.get("www-authenticate"), body]
        return body

    def entry(self, label: str, body: dict[str, Any], *, created: bool = False) -> None:
        entry_id = body["id"]
        created_at = datetime.fromisoformat(body["created_at"])
        updated_at = datetime.fromisoformat(body["updated_at"])
        assert created_at.tzinfo is not None and updated_at >= created_at, (label, body)
        if created:
            assert UUID(entry_id).version == 4 and created_at == updated_at, (
                label,
                body,
            )
            self.generated_entries[entry_id] = label
        normalized = {**body, "updated_at": "<timestamp>"}
        if entry_id in self.generated_entries:
            normalized["id"] = self.generated_entries[entry_id]
            normalized["created_at"] = "<timestamp>"
        cover = body["cover_image"]
        if cover is not None and cover.startswith("/uploads/covers/"):
            path = PurePosixPath(cover)
            assert (
                path.parent == PurePosixPath("/uploads/covers")
                and path.suffix == ".png"
            )
            assert UUID(path.stem).version == 4, (label, cover)
            normalized["cover_image"] = "/uploads/covers/<uuid>.png"
        self.snapshots[label][2] = normalized

    def history(self, label: str, page: dict[str, Any]) -> None:
        returned = page["events"]
        timestamps = [
            datetime.fromisoformat(event["recorded_at"]) for event in returned
        ]
        assert all(timestamp.tzinfo is not None for timestamp in timestamps)
        assert timestamps == sorted(timestamps, reverse=True)
        if page["has_more"]:
            assert datetime.fromisoformat(page["next_cursor"]) == timestamps[-1]
        else:
            assert page["next_cursor"] is None
        for event in returned:
            assert UUID(event["id"]).version == 4
        self.snapshots[label][2] = {
            "events": [
                {**event, "id": "<uuid>", "recorded_at": "<timestamp>"}
                for event in returned
            ],
            "next_cursor": "<cursor>" if page["has_more"] else None,
            "has_more": page["has_more"],
        }


async def exercise_list(probe: Probe, db: asyncpg.Connection, fixture: Fixture) -> None:
    redirect = await probe.client.get(COLLECTION.rstrip("/"), params={"type": "anime"})
    location = urlsplit(redirect.headers["location"])
    assert redirect.status_code == 307
    assert (location.path, location.query) == (COLLECTION, "type=anime")
    probe.snapshots["list-trailing-slash"] = [
        redirect.status_code,
        location.path,
        location.query,
    ]

    await db.executemany(
        """UPDATE entries
           SET title = $2, rating = $3::double precision,
               created_at = created_at + ($4::integer * interval '1 day'),
               updated_at = updated_at + ($4::integer * interval '1 day')
           WHERE id = $1""",
        [
            (fixture.id("anime"), "Anime de prueba", 9.0, 0),
            (fixture.id("game"), "Plan_100% A", 5.0, 1),
            (fixture.id("untracked"), "planX100x B", None, 2),
        ],
    )
    cases = (
        ("list-default", {}, ("untracked", "game", "anime"), 3, 1),
        (
            "list-title",
            {"sort_by": "title", "sort_order": "asc"},
            ("anime", "game", "untracked"),
            3,
            1,
        ),
        (
            "list-rating-asc",
            {"sort_by": "rating", "sort_order": "asc"},
            ("game", "anime", "untracked"),
            3,
            1,
        ),
        (
            "list-rating-desc",
            {"sort_by": "rating"},
            ("anime", "game", "untracked"),
            3,
            1,
        ),
        ("list-type-page", {"type": "anime", "limit": 1, "page": 2}, ("anime",), 2, 2),
        ("list-beyond-end", {"limit": 2, "page": 3}, (), 3, 2),
        ("list-empty", {"type": "manga"}, (), 0, 0),
        ("list-search-case-space", {"search": "  PlAn  "}, ("untracked", "game"), 2, 1),
        ("list-search-wildcards", {"search": "plan_100%"}, ("untracked", "game"), 2, 1),
        ("list-search-escaped", {"search": r"plan\_100\%"}, ("game",), 1, 1),
        ("list-search-apostrophe", {"search": "plan' OR 1 = 1"}, (), 0, 0),
        ("list-search-blank", {"search": "   "}, ("untracked", "game", "anime"), 3, 1),
    )
    for label, params, names, total, pages in cases:
        page = await probe.request(label, "GET", COLLECTION, 200, params=params)
        assert [row["id"] for row in page["entries"]] == [
            str(fixture.id(n)) for n in names
        ], label
        assert (page["total"], page["total_pages"]) == (total, pages), label
        assert (page["page"], page["limit"]) == (
            params.get("page", 1),
            params.get("limit", 15),
        )
        assert all("user_id" not in row for row in page["entries"])
    for label, params in (
        ("list-invalid-page", {"page": 0}),
        ("list-invalid-limit", {"limit": 101}),
        ("list-invalid-enum", {"type": "movie"}),
        ("list-invalid-sort", {"sort_by": "notes", "sort_order": "newest"}),
        ("list-noninteger-page", {"page": "many"}),
    ):
        await probe.request(label, "GET", COLLECTION, 422, params=params)

    await probe.request("list-no-auth", "GET", COLLECTION, 401, anonymous=True)
    device_page = await probe.request(
        "list-device", "GET", COLLECTION, 200, token=fixture.token("active")
    )
    assert device_page == probe.snapshots["list-default"][2]
    probe.snapshots["list-device-state"] = await device_state(db, fixture)
    assert probe.snapshots["list-device-state"] == {"touched": False, "renewed": False}


async def assert_cover(
    probe: Probe, db: asyncpg.Connection, entry: dict[str, Any]
) -> None:
    path = entry["cover_image"]
    image = await probe.client.get(path)
    assert image.status_code == 200 and image.content == PNG, (path, image.status_code)
    assert image.headers["content-type"] == "image/png"
    stored = await db.fetchval(
        "SELECT cover_image FROM entries WHERE id = $1", UUID(entry["id"])
    )
    assert stored == path


async def exercise_create(
    probe: Probe, db: asyncpg.Connection, fixture: Fixture
) -> None:
    data = {
        "title": f"  Fixture de colección {fixture.seed}  ",
        "type": "manga",
        "status": "on_hold",
        "rating": "8.5",
        "year": "2004",
        "notes": "  nota de creación  ",
        "cover_image_url": "https://example.invalid/fixture.png",
        "progress_total": "12",
    }
    await probe.request(
        "create-required-fields", "POST", COLLECTION, 422, data={"title": "Solo"}
    )
    await probe.request(
        "create-invalid-unit",
        "POST",
        COLLECTION,
        422,
        data={**data, "progress_unit": "episodes"},
    )
    await probe.request(
        "create-invalid-form-rating",
        "POST",
        COLLECTION,
        422,
        data={**data, "rating": "no número"},
    )
    await probe.request(
        "create-blank-title", "POST", COLLECTION, 422, data={**data, "title": "   "}
    )
    await probe.request(
        "create-invalid-image", "POST", COLLECTION, 422, data=data, files=BAD_COVER
    )

    created = await probe.request(
        "create-urlencoded", "POST", COLLECTION, 201, data=data
    )
    probe.entry("create-urlencoded", created, created=True)
    expected = {
        "user_id": str(fixture.id("owner")),
        "title": data["title"].strip(),
        "type": data["type"],
        "status": data["status"],
        "rating": 8.5,
        "year": 2004,
        "notes": data["notes"].strip(),
        "cover_image": data["cover_image_url"],
        "progress_unit": "chapters",
        "progress_total": 12,
        "current_progress": 0,
        "has_history": False,
    }
    assert {key: created[key] for key in expected} == expected
    assert created["genres"] is None
    for _ in range(50):
        genres = await db.fetchval("SELECT genres FROM entries WHERE id = $1", UUID(created["id"]))
        if genres is not None:
            break
        await asyncio.sleep(0.1)
    persisted = await db.fetchrow(
        "SELECT genres, cover_image FROM entries WHERE id = $1", UUID(created["id"])
    )
    genres = json.loads(persisted["genres"])
    assert genres == ["Drama", "Acción"]
    assert persisted["cover_image"] == data["cover_image_url"]
    probe.snapshots["create-background-genres"] = {"genres": genres, "cover_image": persisted["cover_image"]}
    await probe.request("create-duplicate", "POST", COLLECTION, 409, data=data)

    game = await probe.request(
        "create-multipart-device",
        "POST",
        COLLECTION,
        201,
        token=fixture.token("active"),
        data={
            **data,
            "title": "Juego con portada",
            "type": "game",
            "progress_total": "12.5",
        },
        files=COVER,
    )
    probe.entry("create-multipart-device", game, created=True)
    assert game["progress_unit"] == "hours" and game["progress_total"] == 12.5
    await assert_cover(probe, db, game)
    probe.snapshots["create-device-state"] = await device_state(db, fixture)
    assert probe.snapshots["create-device-state"] == {"touched": True, "renewed": True}
    assert (
        await db.fetchval(
            "SELECT count(*) FROM entries WHERE user_id = $1", fixture.id("owner")
        )
        == 5
    )


async def exercise_update(
    probe: Probe, db: asyncpg.Connection, fixture: Fixture
) -> None:
    path = fixture.path("untracked")
    patch = {
        "title": "  Manga editado  ",
        "type": "manga",
        "rating": 7.5,
        "notes": "  texto ✓  ",
        "genres": [" Acción ", "acción", "", "Drama"],
    }
    for label, endpoint, status, token, body in (
        ("update-device-rejected", path, 401, fixture.token("active"), patch),
        ("update-other-owner", fixture.path("foreign"), 404, None, patch),
        ("update-blank-title", path, 422, None, {"title": "  "}),
        ("update-null-enum", path, 422, None, {"status": None}),
        ("update-invalid-fields", path, 422, None, {"year": 42, "rating": 11}),
        ("update-incompatible-unit", path, 422, None, {"progress_unit": "hours"}),
    ):
        await probe.request(label, "PUT", endpoint, status, token=token, json=body)
    unchanged = await db.fetchrow(
        "SELECT title, type::text, notes FROM entries WHERE id = $1",
        fixture.id("untracked"),
    )
    assert tuple(unchanged) == ("planX100x B", "anime", None)

    updated = await probe.request("update-legacy", "PUT", path, 200, json=patch)
    probe.entry("update-legacy", updated)
    assert updated["title"] == "Manga editado" and updated["status"] == "watching"
    assert (
        updated["progress_unit"] == "chapters" and updated["current_progress"] is None
    )
    assert updated["notes"] == "texto ✓" and updated["genres"] == ["Acción", "Drama"]
    cleared = await probe.request(
        "update-clear",
        "PUT",
        path,
        200,
        json={"notes": None, "rating": None, "genres": None},
    )
    probe.entry("update-clear", cleared)
    assert all(
        cleared[key] is None
        for key in ("notes", "rating", "genres", "current_progress")
    )
    assert cleared["title"] == updated["title"] and cleared["type"] == updated["type"]
    stored = await db.fetchrow(
        """SELECT title, type::text, progress_unit::text, notes, rating,
                  NULLIF(genres::text, 'null'), current_progress
           FROM entries WHERE id = $1""",
        fixture.id("untracked"),
    )
    assert tuple(stored) == (
        "Manga editado",
        "manga",
        "chapters",
        None,
        None,
        None,
        None,
    )


async def exercise_history(
    probe: Probe, db: asyncpg.Connection, fixture: Fixture
) -> None:
    path = fixture.path("anime")
    history = f"{path}/progress/history"
    reset = f"{path}/progress/reset"
    empty = await probe.request("history-empty", "GET", history, 200)
    assert empty == {"events": [], "next_cursor": None, "has_more": False}
    integral = await probe.request(
        "history-integral-limit", "GET", history, 200, params={"limit": "1.0"}
    )
    assert integral == empty
    for label, verb, endpoint, status, token, params, body in (
        (
            "history-device-rejected",
            "GET",
            history,
            401,
            fixture.token("active"),
            None,
            None,
        ),
        (
            "history-other-owner",
            "GET",
            fixture.path("foreign", "/progress/history"),
            404,
            None,
            None,
            None,
        ),
        ("history-invalid-limit", "GET", history, 422, None, {"limit": 101}, None),
        (
            "history-invalid-cursor",
            "GET",
            history,
            422,
            None,
            {"cursor": "nunca"},
            None,
        ),
        (
            "reset-device-rejected",
            "POST",
            reset,
            401,
            fixture.token("active"),
            None,
            {},
        ),
        (
            "reset-other-owner",
            "POST",
            fixture.path("foreign", "/progress/reset"),
            404,
            None,
            None,
            {},
        ),
        ("reset-invalid-type", "POST", reset, 422, None, None, {"new_type": "movie"}),
        (
            "reset-invalid-total",
            "POST",
            reset,
            422,
            None,
            None,
            {"new_progress_total": -1},
        ),
    ):
        await probe.request(
            label, verb, endpoint, status, token=token, params=params, json=body
        )
    assert await events(db, fixture, "anime") == []
    assert await events(db, fixture, "foreign") == []

    for amount in (2, 4):
        label = f"history-write-{amount}"
        updated = await probe.request(
            label, "POST", f"{path}/progress", 200, json={"new_value": amount}
        )
        probe.entry(label, updated)
        assert updated["current_progress"] == amount and updated["has_history"]
    await probe.request(
        "update-with-history-type", "PUT", path, 409, json={"type": "manga"}
    )
    await probe.request(
        "update-with-history-unit", "PUT", path, 409, json={"progress_unit": "chapters"}
    )
    await probe.request(
        "update-less-than-progress", "PUT", path, 422, json={"progress_total": 3}
    )
    await probe.request(
        "reset-fractional-total", "POST", reset, 500, json={"new_progress_total": 2.5}
    )
    assert [row["current_value"] for row in await events(db, fixture, "anime")] == [
        2,
        4,
    ]
    restarted = await probe.request(
        "reset-owner",
        "POST",
        reset,
        200,
        json={"new_type": "manga", "new_progress_total": 20, "reason": "Edición nueva"},
    )
    probe.entry("reset-owner", restarted)
    assert (restarted["type"], restarted["progress_unit"]) == ("manga", "chapters")
    assert (restarted["progress_total"], restarted["current_progress"]) == (20, 0)
    assert restarted["has_history"] and restarted["status"] == "watching"
    stored = await db.fetchrow(
        """SELECT type::text, progress_unit::text, progress_total, current_progress, status::text
           FROM entries WHERE id = $1""",
        fixture.id("anime"),
    )
    assert tuple(stored) == ("manga", "chapters", 20, 0, "watching")

    cursor: str | None = None
    for number, (kind, previous, current, unit) in enumerate(
        (
            ("reset", 4, 0, "chapters"),
            ("update", 2, 4, "episodes"),
            ("update", 0, 2, "episodes"),
        ),
        start=1,
    ):
        label = f"history-page-{number}"
        params: dict[str, str | int] = {"limit": 1}
        if cursor is not None:
            params["cursor"] = cursor
        page = await probe.request(label, "GET", history, 200, params=params)
        (event,) = page["events"]
        assert event["entry_id"] == str(fixture.id("anime"))
        assert event["user_id"] == str(fixture.id("owner")) and event["source"] == "web"
        assert event["event_type"] == kind and event["unit"] == unit
        assert (event["previous_value"], event["current_value"]) == (previous, current)
        assert event["delta"] == current - previous
        assert page["has_more"] == (number < 3)
        probe.history(label, page)
        cursor = page["next_cursor"]

    persisted = await events(db, fixture, "anime")
    assert [row["event_type"] for row in persisted] == ["update", "update", "reset"]
    assert persisted[-1]["note"] == "Reinicio del seguimiento: Edición nueva"
    probe.snapshots["history-db"] = persisted


async def exercise_cover_and_delete(
    probe: Probe, db: asyncpg.Connection, fixture: Fixture
) -> None:
    path = fixture.path("anime")
    foreign = fixture.path("foreign")
    cover = f"{path}/cover"
    await probe.request(
        "cover-device-rejected",
        "POST",
        cover,
        401,
        files=COVER,
        token=fixture.token("active"),
    )
    await probe.request(
        "cover-other-owner", "POST", f"{foreign}/cover", 404, files=COVER
    )
    await probe.request("cover-invalid-bytes", "POST", cover, 422, files=BAD_COVER)
    oversized = PNG.ljust(5 * 1024 * 1024 + 1, b"\0")
    await probe.request(
        "cover-too-large",
        "POST",
        cover,
        422,
        files={"cover_image": ("fixture.png", oversized, "image/png")},
    )
    assert (
        await db.fetchval(
            "SELECT cover_image FROM entries WHERE id = $1", fixture.id("foreign")
        )
        is None
    )
    assert (
        await db.fetchval(
            "SELECT cover_image FROM entries WHERE id = $1", fixture.id("anime")
        )
        is None
    )

    updated = await probe.request("cover-upload", "POST", cover, 200, files=COVER)
    probe.entry("cover-upload", updated)
    assert updated["has_history"]
    await assert_cover(probe, db, updated)

    await probe.request("delete-other-owner", "DELETE", foreign, 404)
    await probe.request(
        "delete-device-rejected", "DELETE", path, 401, token=fixture.token("active")
    )
    assert len(await events(db, fixture, "anime")) == 3
    await probe.request("delete-owner", "DELETE", path, 204)
    await probe.request("delete-missing", "DELETE", path, 404)
    await probe.request("delete-read", "GET", path, 404)
    await probe.request("delete-history", "GET", f"{path}/progress/history", 404)
    assert await events(db, fixture, "anime") == []
    assert (
        await db.fetchval(
            "SELECT count(*) FROM entries WHERE id = $1", fixture.id("foreign")
        )
        == 1
    )
    assert (
        await db.fetchval(
            "SELECT count(*) FROM entries WHERE id = $1", fixture.id("anime")
        )
        == 0
    )


async def exercise(
    client: httpx.AsyncClient, db: asyncpg.Connection, fixture: Fixture, secret: str
) -> dict[str, Any]:
    probe = Probe(client, access_token(secret, fixture.id("owner")))
    await exercise_list(probe, db, fixture)
    await exercise_create(probe, db, fixture)
    await exercise_update(probe, db, fixture)
    await exercise_history(probe, db, fixture)
    await exercise_cover_and_delete(probe, db, fixture)
    return probe.snapshots


async def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--python-url", default="http://127.0.0.1:18451")
    parser.add_argument("--rust-url", default="http://127.0.0.1:18452")
    parser.add_argument("--backend", choices=("python", "rust", "both"), default="both")
    options = parser.parse_args()
    secret = os.environ["GLYPHLOG_PARITY_SECRET"]
    backends = ("python", "rust") if options.backend == "both" else (options.backend,)
    targets = [
        Target(
            getattr(options, f"{name}_url"),
            os.environ[f"GLYPHLOG_PARITY_{name.upper()}_DSN"],
        )
        for name in backends
    ]
    if len(targets) == 2 and (
        targets[0].dsn == targets[1].dsn or targets[0].url == targets[1].url
    ):
        parser.error("La paridad requiere dos servidores y dos bases independientes")

    namespace = uuid4()
    for seed in (1, 4, 11):
        fixture = Fixture(namespace, seed)

        async def run(
            client: httpx.AsyncClient, db: asyncpg.Connection
        ) -> dict[str, Any]:
            return await exercise(client, db, fixture, secret)

        snapshots = [await with_fixture(target, fixture, run) for target in targets]
        if len(snapshots) == 2:
            for label in sorted(snapshots[0].keys() | snapshots[1].keys()):
                before, after = (snapshot.get(label) for snapshot in snapshots)
                assert before == after, (seed, label, before, after)
        print(
            f"Semilla {seed}: {len(snapshots[0])} comprobaciones en {', '.join(backends)}"
        )


if __name__ == "__main__":
    asyncio.run(main())
