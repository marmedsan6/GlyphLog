"""Compara perfil y estadísticas contra FastAPI con PostgreSQL y uploads desechables."""

import asyncio
import os
from collections import Counter
from datetime import datetime, time, timedelta, timezone
from io import BytesIO
from pathlib import Path
from typing import Any
from uuid import uuid4

import asyncpg
import httpx
from collection_parity import Probe
from entries_parity import Fixture, Target, access_token, with_fixture
from PIL import Image

PROFILE = "/api/v1/users/me"
AVATAR = f"{PROFILE}/avatar"
STATS = "/api/v1/stats/overview"
LIMIT = 2 * 1024 * 1024


async def profile(probe: Probe, db: asyncpg.Connection, fixture: Fixture) -> None:
    owner, other = (fixture.id(name) for name in ("owner", "other"))

    async def patch(label: str, body: Any, status: int = 200, **kwargs: Any) -> dict:
        return await probe.request(label, "PATCH", PROFILE, status, json=body, **kwargs)

    async def row() -> asyncpg.Record:
        return await db.fetchrow(
            "SELECT email, username, bio, updated_at FROM users WHERE id=$1", owner
        )

    before = await row()
    initial = await probe.request("profile", "GET", PROFILE, 200)
    assert initial == {
        "id": str(owner),
        "email": before["email"],
        "username": None,
        "bio": None,
        "avatar_url": f"https://api.dicebear.com/9.x/pixel-art/svg?seed={owner}",
    }
    await probe.request("profile-no-jwt", "GET", PROFILE, 401, anonymous=True)
    await probe.request("profile-device", "GET", PROFILE, 401, token=fixture.token("active"))
    await probe.request(
        "profile-missing-user",
        "GET",
        PROFILE,
        401,
        token=access_token(os.environ["GLYPHLOG_PARITY_SECRET"], fixture.id("missing")),
    )
    await patch("patch-auth-before-fields", {"username": False}, 401, anonymous=True)
    response = await probe.client.patch(
        PROFILE, content=b"{", headers={"Content-Type": "application/json"}
    )
    assert (response.status_code, response.json()) == (422, {"detail": "JSON decode error"})
    probe.snapshots["patch-json-before-auth"] = [response.status_code, response.json()]
    for label, token, expected in (
        ("patch-no-content-type-auth", None, 401),
        ("patch-no-content-type-body", probe.web, 422),
    ):
        response = await probe.client.patch(
            PROFILE, content=b"{}", headers={"Authorization": f"Bearer {token}"} if token else {}
        )
        assert response.status_code == expected
        probe.snapshots[label] = [response.status_code, response.json()]
    errors = await patch("patch-multiple-fields", {"bio": [], "username": 42}, 422)
    assert errors == {"detail": "Input should be a valid string; Input should be a valid string"}
    await patch("patch-invalid-lengths", {"bio": " " + "é" * 500, "username": "x"}, 422)
    await patch("patch-invalid-pattern", {"username": "a-c"}, 422)
    await patch("patch-empty-username", {"username": ""}, 422)
    await patch("patch-non-object", [], 422)
    await patch("patch-missing", None, 422)
    assert await row() == before

    result = await patch(
        "patch-update", {"username": "ABC", "bio": "\u001c Texto 🐈 \u0085", "email": "ignored"}
    )
    after = await row()
    assert result == {**initial, "username": "abc", "bio": "Texto 🐈"}
    assert after["updated_at"] > before["updated_at"]
    probe.snapshots["profile-db"] = [after[k] for k in ("email", "username", "bio")]
    for label, body in (
        ("same", {"username": "ABC", "bio": "Texto 🐈"}),
        ("omit", {"email": "ignored"}),
        ("null", {"username": None, "bio": None}),
        ("empty-bio", {"bio": ""}),
        ("spaces-bio", {"bio": "\t \n"}),
    ):
        assert await patch(f"patch-{label}", body) == result
        assert await row() == after

    await db.execute("UPDATE users SET username='xyz' WHERE id=$1", other)
    await patch("patch-case-conflict", {"username": "XYZ"}, 409)
    await patch("patch-wildcard-conflict", {"username": "x_z"}, 409)
    await patch("patch-multiple-matches", {"username": "___"}, 500)
    assert await row() == after


def image_bytes(image_format: str, mode: str = "RGB", **kwargs: Any) -> bytes:
    stream = BytesIO()
    color = (220, 30, 50, 128) if mode == "RGBA" else (220, 30, 50)
    Image.new(mode, (13, 9), color).save(stream, image_format, **kwargs)
    return stream.getvalue()


def multipart(content: bytes) -> dict:
    return {"avatar": ("arbitrary.bin", content, "application/octet-stream")}


async def avatars(probe: Probe, db: asyncpg.Connection, fixture: Fixture, uploads: Path) -> None:
    owner = fixture.id("owner")
    filename = f"{owner}.webp"
    path = uploads / "avatars" / filename
    url = f"/uploads/avatars/{filename}"

    async def stored() -> asyncpg.Record:
        return await db.fetchrow("SELECT avatar_filename, updated_at FROM users WHERE id=$1", owner)

    async def upload(label: str, content: bytes) -> None:
        label = f"avatar-{label}"
        result = await probe.request(label, "POST", AVATAR, 200, files=multipart(content))
        assert result == {"avatar_url": url}
        assert (await stored())["avatar_filename"] == filename
        response = await probe.client.get(url)
        assert (response.status_code, response.headers.get("content-type")) == (
            200,
            "application/octet-stream",
        ), (label, response.status_code, response.headers.get("content-type"))
        assert path.read_bytes() == response.content
        with Image.open(BytesIO(response.content)) as output:
            assert (output.format, output.size, output.mode, output.n_frames) == (
                "WEBP",
                (13, 9),
                "RGB",
                1,
            )
            # La compresión de Pillow puede desplazar algún canal. El color distingue
            # composición con fondo, descarte de alfa y selección del fotograma.
            pixel = output.getpixel((6, 4))
            assert all(abs(a - b) <= 5 for a, b in zip(pixel, (220, 30, 50))), pixel
            probe.snapshots[f"{label}-file"] = [output.format, output.size, output.mode]

    async def malformed(label: str, token: bool, **kwargs: Any) -> httpx.Response:
        headers = kwargs.pop("headers", {})
        if token:
            headers["Authorization"] = f"Bearer {probe.web}"
        response = await probe.client.post(AVATAR, headers=headers, **kwargs)
        probe.snapshots[label] = [response.status_code, response.json()]
        return response

    baseline = await stored()
    await probe.request("avatar-auth-before-field", "POST", AVATAR, 401, anonymous=True)
    await probe.request("avatar-device", "POST", AVATAR, 401, token=fixture.token("active"))
    missing = await probe.request("avatar-required", "POST", AVATAR, 422)
    assert missing == {"detail": "Field required"}
    await probe.request(
        "avatar-wrong-name", "POST", AVATAR, 422, files={"photo": ("a", b"x", "x/x")}
    )
    assert (
        await malformed("avatar-text-part", True, files={"avatar": (None, "text")})
    ).status_code == 422
    assert (
        await malformed("avatar-empty-part", True, files={"avatar": (None, "")})
    ).status_code == 422
    boundary = await malformed(
        "avatar-boundary-before-auth",
        False,
        content=b"x",
        headers={"Content-Type": "multipart/form-data"},
    )
    assert (boundary.status_code, boundary.json()) == (
        400,
        {"detail": "Missing boundary in multipart."},
    )
    long_text = await malformed(
        "avatar-oversized-text-before-auth", False, files={"note": (None, "x" * (LIMIT // 2 + 1))}
    )
    assert (long_text.status_code, long_text.json()) == (
        400,
        {"detail": "Part exceeded maximum size of 1024KB."},
    ), (long_text.status_code, long_text.json())
    assert await stored() == baseline

    png = image_bytes("PNG", "RGBA")
    await upload("png-alpha", png)
    assert (await stored())["updated_at"] > baseline["updated_at"]
    original = await stored()
    await upload("jpeg-replace", image_bytes("JPEG"))
    assert await stored() == original  # El nombre determinista ya estaba en BD.
    await upload("webp", image_bytes("WEBP", "RGBA", lossless=True))
    cmyk = BytesIO()
    Image.new("CMYK", (13, 9), (35, 225, 205, 0)).save(cmyk, "JPEG")
    await upload("jpeg-cmyk", cmyk.getvalue())
    for image_format in ("WEBP", "PNG"):
        await upload(
            f"{image_format.lower()}-animated",
            image_bytes(
                image_format,
                "RGBA",
                save_all=True,
                duration=40,
                loop=0,
                append_images=[Image.new("RGBA", (13, 9), (0, 100, 255, 255))],
            ),
        )
    await upload("exact-size", png.ljust(LIMIT, b"\x00"))

    for label, content, message in (
        (
            "format-before-size",
            b"x" * (LIMIT + 1),
            "Formato de imagen no válido. Usa JPG, PNG o WebP.",
        ),
        ("over-limit", png.ljust(LIMIT + 1, b"\x00"), "La imagen no puede superar los 2MB."),
        (
            "broken-png",
            png[:10],
            "No se pudo procesar la imagen. Asegúrate de que sea un archivo válido.",
        ),
        ("gif-rejected", image_bytes("GIF"), "Formato de imagen no válido. Usa JPG, PNG o WebP."),
    ):
        result = await probe.request(label, "POST", AVATAR, 422, files=multipart(content))
        assert result == {"detail": message}
        assert not path.exists()
        assert await stored() == original
    assert (await probe.request("avatar-stale-reference", "GET", PROFILE, 200))["avatar_url"] == url
    assert (await probe.client.get(url)).status_code == 404
    wide = BytesIO()
    Image.new("RGB", (16384, 1)).save(wide, "PNG")
    response = await probe.request(
        "avatar-webp-dimension-limit", "POST", AVATAR, 500, files=multipart(wide.getvalue())
    )
    assert response == {"detail": "Internal server error"}
    assert not path.exists() and await stored() == original

    # Un nombre antiguo puede provenir de una versión previa o de una migración.
    legacy = uploads / "avatars" / f"legacy-{owner}.png"
    legacy.write_bytes(png)
    await db.execute("UPDATE users SET avatar_filename=$2 WHERE id=$1", owner, legacy.name)
    await upload("legacy-replace", png)
    assert not legacy.exists()
    removed = await probe.request("avatar-delete", "DELETE", AVATAR, 200)
    assert removed["avatar_url"] == f"https://api.dicebear.com/9.x/pixel-art/svg?seed={owner}"
    assert not path.exists() and (await stored())["avatar_filename"] is None
    cleared = await stored()
    assert await probe.request("avatar-delete-again", "DELETE", AVATAR, 200) == removed
    assert await stored() == cleared


async def stats(probe: Probe, db: asyncpg.Connection, fixture: Fixture) -> None:
    owner, other = (fixture.id(name) for name in ("owner", "other"))
    await db.execute("DELETE FROM entries WHERE user_id=$1", owner)
    empty = await probe.request("stats-empty", "GET", STATS, 200)
    assert empty == {
        "total_entries": 0,
        "by_type": dict.fromkeys(("anime", "manga", "game"), 0),
        "by_status": dict.fromkeys(
            ("watching", "completed", "on_hold", "dropped", "plan_to_watch"), 0
        ),
        "avg_rating": 0.0,
        "avg_rating_by_type": dict.fromkeys(("anime", "manga", "game"), 0.0),
        "completion_rate": 0.0,
        "completion_rate_by_type": dict.fromkeys(("anime", "manga", "game"), 0.0),
        "top_genres": [],
        "rating_distribution": {},
        "total_progress": {},
        "entries_by_month": [],
        "current_streak_days": 0,
    }
    await probe.request("stats-anonymous", "GET", STATS, 401, anonymous=True)
    for kind in ("expired", "pending", "revoked"):
        await probe.request(f"stats-{kind}", "GET", STATS, 401, token=fixture.token(kind))

    assert await db.fetchval("SHOW TimeZone") == os.environ["GLYPHLOG_PARITY_PG_TZ"]
    pg_zone = timezone(
        timedelta(
            hours={"Etc/GMT+12": -12, "Pacific/Kiritimati": 14}[os.environ["GLYPHLOG_PARITY_PG_TZ"]]
        )
    )
    assert datetime.now(pg_zone).date() != datetime.now().date()
    cutoff = (datetime.now() - timedelta(days=365)).astimezone(timezone.utc)
    month_boundary = datetime.now(pg_zone).replace(day=1, hour=0, minute=0, second=0, microsecond=0)
    near_cutoff = timedelta(minutes=3)
    entries = [
        ("anime", "completed", "episodes", "1.25", "7.5", month_boundary - timedelta(seconds=1)),
        ("anime", "watching", "episodes", "2.75", "8.5", month_boundary),
        ("manga", "on_hold", "volumes", "0", None, cutoff + near_cutoff),
        ("game", "dropped", "hours", "5.5", "0.5", cutoff - near_cutoff),
        ("game", "plan_to_watch", None, None, "9.0", month_boundary),
    ]
    if fixture.seed == 4:
        entries[0] = ("anime", "completed", "episodes", "1.15", "5.1", entries[0][-1])
        entries[1] = ("anime", "watching", "episodes", "2.80", "8.2", entries[1][-1])
        entries[4] = ("game", "plan_to_watch", None, None, "9.3", month_boundary)
    await db.executemany(
        """INSERT INTO entries
           (id, user_id, title, type, status, progress_unit, current_progress,
            rating, genres, created_at)
           VALUES ($1,$2,$3,$4::text::entry_type,$5::text::entry_status,$6::text::progress_unit,
                   $7::text::numeric,$8::text::numeric,'["Acción"]',$9)""",
        [(fixture.id(f"metric-{i}"), owner, f"Sonda {i}", *row) for i, row in enumerate(entries)],
    )
    expected_months = Counter(
        row[-1].astimezone(pg_zone).strftime("%Y-%m") for i, row in enumerate(entries) if i != 3
    )
    updated = await probe.request("stats-seeded", "GET", STATS, 200)
    assert updated["entries_by_month"] == [[m, n] for m, n in sorted(expected_months.items())], (
        cutoff,
        updated["entries_by_month"],
        expected_months,
    )
    assert updated["total_entries"] == 5 and updated["by_type"] == {
        "anime": 2,
        "manga": 1,
        "game": 2,
    }
    assert updated["by_status"] == dict.fromkeys(empty["by_status"], 1)
    assert updated["avg_rating"] == (5.775 if fixture.seed == 4 else 6.375)
    assert updated["avg_rating_by_type"] == {
        "anime": (5.1 + 8.2) / 2 if fixture.seed == 4 else 8.0,
        "manga": 0.0,
        "game": 4.9 if fixture.seed == 4 else 4.75,
    }
    distribution = {"5": 1, "8": 1, "9": 1} if fixture.seed == 4 else {"8": 2, "9": 1}
    assert updated["rating_distribution"] == {
        **dict.fromkeys(map(str, range(1, 11)), 0),
        **distribution,
    }
    assert updated["completion_rate"] == 20.0
    assert updated["completion_rate_by_type"] == {"anime": 50.0, "manga": 0.0, "game": 0.0}
    assert updated["top_genres"] == [] and updated["total_progress"] == {
        "episodes": 3.95 if fixture.seed == 4 else 4.0,
        "volumes": 0.0,
        "hours": 5.5,
    }
    today = datetime.combine(datetime.now().date(), time.min, tzinfo=pg_zone)

    async def add_event(n: int, entry: str, when: datetime, actor: Any, kind: str) -> None:
        await db.execute(
            """INSERT INTO progress_events
               (id,entry_id,unit,source,event_type,current_value,recorded_at,user_id)
               VALUES($1,$2,'episodes','web',$3::text::progress_event_type,100,$4,$5)""",
            fixture.id(f"event-{n}"),
            fixture.id(entry),
            kind,
            when,
            actor,
        )

    await add_event(0, "metric-0", today - timedelta(seconds=1), other, "update")
    await add_event(1, "foreign", today, owner, "update")
    assert (await probe.request("stats-yesterday-only", "GET", STATS, 200))[
        "current_streak_days"
    ] == 0
    await add_event(2, "metric-0", today, None, "reset")
    await add_event(3, "metric-1", today + timedelta(seconds=1), owner, "update")
    assert (await probe.request("stats-midnight", "GET", STATS, 200))["current_streak_days"] == 2
    if fixture.seed == 11:
        for day in range(2, 102):
            await add_event(day + 2, "metric-1", today - timedelta(days=day), owner, "update")
        limited = await probe.request("stats-streak-limit", "GET", STATS, 200)
        assert limited["current_streak_days"] == 100
        await add_event(200, "metric-0", today + timedelta(days=1), owner, "update")
        future = await probe.request("stats-future-breaks-streak", "GET", STATS, 200)
        assert future["current_streak_days"] == 0
    device_id = fixture.id("active")
    before = await db.fetchrow("SELECT * FROM device_tokens WHERE id=$1", device_id)
    web = await probe.request("stats-web", "GET", STATS, 200)
    assert (
        await probe.request("stats-device", "GET", STATS, 200, token=fixture.token("active")) == web
    )
    after = await db.fetchrow("SELECT * FROM device_tokens WHERE id=$1", device_id)
    assert after == before
    probe.snapshots["stats-device-db"] = [after["last_used_at"], after["expires_at"].isoformat()]


async def main() -> None:
    secret = os.environ["GLYPHLOG_PARITY_SECRET"]
    targets = [
        (
            Target(f"http://127.0.0.1:{port}", os.environ[f"GLYPHLOG_PARITY_{name}_DSN"]),
            Path(os.environ[f"GLYPHLOG_PARITY_{name}_UPLOADS"]),
        )
        for port, name in ((18451, "PYTHON"), (18452, "RUST"))
    ]
    assert targets[0][0].dsn != targets[1][0].dsn
    namespace = uuid4()
    for seed in (1, 4, 11):
        fixture = Fixture(namespace, seed)
        observations = []
        for target, uploads in targets:

            async def run(client: httpx.AsyncClient, db: asyncpg.Connection) -> dict:
                probe = Probe(client, access_token(secret, fixture.id("owner")))
                await profile(probe, db, fixture)
                await avatars(probe, db, fixture, uploads)
                await stats(probe, db, fixture)
                return probe.snapshots

            observations.append(await with_fixture(target, fixture, run))
        before, after = observations
        for label in sorted(before.keys() | after.keys()):
            assert before.get(label) == after.get(label), (
                seed,
                label,
                before.get(label),
                after.get(label),
            )
        print(f"Semilla {seed}: {len(before)} comprobaciones de perfil y estadísticas")


if __name__ == "__main__":
    asyncio.run(main())
