"""Compare the FastAPI and Rust entry slices with identical PostgreSQL fixtures."""

import argparse
import asyncio
import hashlib
import json
import os
import statistics
import time
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
from urllib.parse import urlsplit
from uuid import UUID, uuid4, uuid5

import asyncpg
import httpx
import jwt


@dataclass(frozen=True)
class Target:
    url: str
    dsn: str

    def __post_init__(self) -> None:
        http = urlsplit(self.url)
        database = urlsplit(self.dsn)
        loopback = {"127.0.0.1", "::1", "localhost"}
        if http.scheme != "http" or http.hostname not in loopback:
            raise ValueError("El servidor de paridad debe estar publicado en loopback")
        if database.hostname not in loopback or database.path not in {
            "/glyphlog_python",
            "/glyphlog_rust",
        }:
            raise ValueError("Usa una base desechable local glyphlog_python o glyphlog_rust")


@dataclass(frozen=True)
class Fixture:
    namespace: UUID
    seed: int

    def id(self, name: str) -> UUID:
        return uuid5(self.namespace, f"{self.seed}/{name}")

    def token(self, name: str) -> str:
        return f"dt_{self.id(name).hex}"

    def path(self, entry: str, suffix: str = "") -> str:
        return f"/api/v1/entries/{self.id(entry)}{suffix}"


async def populate(db: asyncpg.Connection, fixture: Fixture) -> None:
    owner, other = (fixture.id(name) for name in ("owner", "other"))
    fixed_time = datetime(2024, 1, 1, tzinfo=timezone.utc)
    async with db.transaction():
        await db.executemany(
            "INSERT INTO users (id, email) VALUES ($1, $2)",
            [(uid, f"parity-{uid.hex}@example.invalid") for uid in (owner, other)],
        )
        await db.executemany(
            """INSERT INTO entries
                 (id, user_id, title, type, status, progress_unit, progress_total,
                  current_progress, genres, created_at, updated_at)
               VALUES ($1, $2, $3, $4::text::entry_type, $5::text::entry_status,
                       $6::text::progress_unit, $7::integer, $8::integer,
                       $9::json, $10, $10)""",
            [
                (
                    fixture.id("anime"),
                    owner,
                    "Anime de prueba",
                    "anime",
                    "watching",
                    "episodes",
                    12,
                    0,
                    '["Acción"]',
                    fixed_time,
                ),
                (
                    fixture.id("game"),
                    owner,
                    "Juego de prueba",
                    "game",
                    "watching",
                    "hours",
                    None,
                    None,
                    "null",
                    fixed_time,
                ),
                (
                    fixture.id("untracked"),
                    owner,
                    "Sin unidad",
                    "anime",
                    "watching",
                    None,
                    None,
                    None,
                    None,
                    fixed_time,
                ),
                (
                    fixture.id("foreign"),
                    other,
                    "Entrada ajena",
                    "manga",
                    "watching",
                    "chapters",
                    8,
                    0,
                    "[]",
                    fixed_time,
                ),
            ],
        )
        await db.executemany(
            """INSERT INTO device_tokens
                   (id, user_id, device_name, token_hash, expires_at, is_revoked, pairing_code)
               VALUES ($1, $2, $3, $4, $5, $6, $7)""",
            [
                (
                    fixture.id(kind),
                    owner,
                    kind,
                    hashlib.sha256(fixture.token(kind).encode()).hexdigest(),
                    fixed_time if kind == "expired" else fixed_time.replace(year=2090),
                    kind == "revoked",
                    fixture.id(kind).hex[:10] if kind == "pending" else None,
                )
                for kind in ("active", "expired", "revoked", "pending")
            ],
        )


async def events(db: asyncpg.Connection, fixture: Fixture, entry: str) -> list[dict]:
    rows = await db.fetch(
        """SELECT previous_value::float8, current_value::float8, unit::text, note, source,
                  event_type::text, user_id::text
           FROM progress_events WHERE entry_id = $1 ORDER BY recorded_at, id""",
        fixture.id(entry),
    )
    return [dict(row) for row in rows]


async def device_state(db: asyncpg.Connection, fixture: Fixture) -> dict:
    row = await db.fetchrow(
        """SELECT last_used_at IS NOT NULL AS touched,
           expires_at >= now() + interval '89 days'
             AND expires_at <= now() + interval '91 days' AS renewed
           FROM device_tokens WHERE id = $1""",
        fixture.id("active"),
    )
    return dict(row)


def access_token(secret: str, user: UUID, *, expired: bool = False) -> str:
    expires_at = datetime.now(timezone.utc) + timedelta(hours=-1 if expired else 1)
    return jwt.encode({"sub": str(user), "exp": expires_at}, secret, algorithm="HS256")


async def exercise(
    client: httpx.AsyncClient, db: asyncpg.Connection, fixture: Fixture, secret: str
) -> dict:
    observed = {}
    web = access_token(secret, fixture.id("owner"))
    device = fixture.token("active")
    current_update: dict[str, datetime] = {}

    async def request(
        name: str,
        status: int,
        entry: str = "anime",
        *,
        token: str | None = web,
        payload: dict | None = None,
        changed: bool = False,
    ) -> None:
        headers = {} if token is None else {"Authorization": f"Bearer {token}"}
        response = await (
            client.get(fixture.path(entry), headers=headers)
            if payload is None
            else client.post(fixture.path(entry, "/progress"), headers=headers, json=payload)
        )
        assert response.status_code == status, (name, response.status_code, response.text)
        body = response.json()
        if status == 200:
            updated = datetime.fromisoformat(body.pop("updated_at"))
            first = datetime.fromisoformat(body["created_at"])
            before = current_update.get(entry, first)
            assert updated > before if changed else updated == before, (name, updated, before)
            current_update[entry] = updated
        observed[name] = [status, response.headers.get("www-authenticate"), body]

    await request("owner-read", 200)
    assert observed["owner-read"][2]["has_history"] is False
    await request("device-read", 200, token=device)
    observed["read-device-state"] = await device_state(db, fixture)
    assert observed["read-device-state"] == {"touched": False, "renewed": False}
    await request("foreign-read", 404, "foreign")
    await request("missing-read", 404, "missing")
    await request("unauthenticated", 401, token=None)
    await request("expired-jwt", 401, token=access_token(secret, fixture.id("owner"), expired=True))
    await request("unknown-jwt-user", 401, token=access_token(secret, fixture.id("missing")))
    for kind in ("expired", "revoked", "pending", "invalid"):
        await request(f"device-{kind}", 401, token=fixture.token(kind))
    await request("untracked-write", 422, "untracked", payload={"new_value": 1})
    await request("foreign-write", 404, "foreign", payload={"new_value": 1})
    await request("missing-write", 404, "missing", payload={"new_value": 1})
    await request("above-total", 422, token=device, payload={"new_value": 13})
    await request("fractional-episode", 422, payload={"new_value": 1.5})
    await request("negative", 422, payload={"new_value": -1})
    await request("excess-precision", 422, "game", payload={"new_value": 1.125})
    await request("missing-value", 422, payload={"note": ""})
    await request("long-note", 422, payload={"new_value": 1, "note": "é" * 1001})
    await request(
        "invalid-field-types",
        422,
        payload={
            "new_value": {"n": 3},
            "note": 12,
            "mark_completed": "maybe",
        },
    )
    raw_cases = (
        ("empty-body", b"", "application/json"),
        ("null-body", b"null", "application/json"),
        ("malformed-json", b'{"new_value":', "application/json"),
        ("array-body", b"[]", "application/json"),
        ("wrong-content-type", b'{"new_value":2}', "text/plain"),
    )
    for name, content, content_type in raw_cases:
        response = await client.post(
            fixture.path("anime", "/progress"),
            content=content,
            headers={"Authorization": f"Bearer {web}", "Content-Type": content_type},
        )
        assert response.status_code == 422, (name, response.status_code, response.text)
        observed[name] = [422, response.json()]
    vendor_json = await client.post(
        fixture.path("untracked", "/progress"),
        content=b'{"new_value":1}',
        headers={"Authorization": f"Bearer {web}", "Content-Type": "application/vnd.glyphlog+json"},
    )
    assert vendor_json.status_code == 422 and "seguimiento de progreso" in vendor_json.text
    observed["vendor-json"] = [422, vendor_json.json()]
    assert await events(db, fixture, "anime") == []
    assert await device_state(db, fixture) == observed["read-device-state"]

    await request(
        "anime-increase",
        200,
        payload={"new_value": fixture.seed, "mark_completed": True},
        changed=True,
    )
    assert observed["anime-increase"][2]["status"] == "watching"
    await request("anime-same-progress", 200, payload={"new_value": fixture.seed})
    await request("anime-decrease", 200, payload={"new_value": 0}, changed=True)
    await request("anime-reaches-total", 200, payload={"new_value": 12}, changed=True)
    assert observed["anime-reaches-total"][2]["status"] == "watching"
    await request(
        "anime-completed",
        200,
        token=device,
        payload={"new_value": 12, "mark_completed": True, "note": "Visto ✓"},
        changed=True,
    )
    assert observed["anime-completed"][2]["status"] == "completed"
    await request("anime-history", 200)
    assert observed["anime-history"][2]["has_history"] is True
    await request(
        "hours-no-total",
        200,
        "game",
        payload={"new_value": "1.25", "mark_completed": "true"},
        changed=True,
    )
    assert observed["hours-no-total"][2]["status"] == "watching"
    observed["anime-events"] = await events(db, fixture, "anime")
    observed["game-events"] = await events(db, fixture, "game")
    observed["write-device-state"] = await device_state(db, fixture)
    assert observed["write-device-state"] == {"touched": True, "renewed": True}
    assert [row["source"] for row in observed["anime-events"]] == ["web"] * 4 + [
        "browser_extension"
    ]
    assert observed["game-events"][0]["previous_value"] is None

    # El orden de llegada puede variar. Comprueba el encadenado de valores en ambas bases.
    responses = await asyncio.gather(
        *(
            client.post(
                fixture.path("game", "/progress"),
                headers={"Authorization": f"Bearer {web}"},
                json={"new_value": value},
            )
            for value in (2, 3)
        )
    )
    assert all(response.status_code == 200 for response in responses)
    new_events = (await events(db, fixture, "game"))[1:]
    first, second = sorted(new_events, key=lambda row: row["previous_value"] != 1.25)
    assert first["previous_value"] == 1.25 and second["previous_value"] == first["current_value"]
    assert {first["current_value"], second["current_value"]} == {2, 3}
    final = await client.get(fixture.path("game"), headers={"Authorization": f"Bearer {web}"})
    assert final.json()["current_progress"] == second["current_value"]
    observed["concurrent-writes"] = [200, 200]
    return observed


async def benchmark(
    client: httpx.AsyncClient, fixture: Fixture, secret: str, rounds: int, server_pid: int
) -> dict:
    client.headers["Authorization"] = f"Bearer {access_token(secret, fixture.id('owner'))}"

    async def workload(index: int) -> tuple[float, float]:
        start = time.perf_counter()
        read = await client.get(fixture.path("anime"))
        elapsed_read = (time.perf_counter() - start) * 1000
        read.raise_for_status()
        start = time.perf_counter()
        write = await client.post(
            fixture.path("anime", "/progress"), json={"new_value": index % 12}
        )
        elapsed_write = (time.perf_counter() - start) * 1000
        write.raise_for_status()
        return elapsed_read, elapsed_write

    for index in range(20):
        await workload(index)
    start = time.perf_counter()
    elapsed = [await workload(index) for index in range(rounds)]
    total = (time.perf_counter() - start) * 1000
    with open(f"/proc/{server_pid}/status", encoding="utf-8") as file:
        peak_rss = next(int(line.split()[1]) for line in file if line.startswith("VmHWM:")) / 1024
    reads, writes = zip(*elapsed, strict=True)
    return {
        "requests": 2 * rounds,
        "wall_time_ms": round(total, 2),
        "peak_rss_mib": round(peak_rss, 2),
        "read_p50_ms": round(statistics.median(reads), 2),
        "read_p95_ms": round(sorted(reads)[int(rounds * 0.95) - 1], 2),
        "write_p50_ms": round(statistics.median(writes), 2),
        "write_p95_ms": round(sorted(writes)[int(rounds * 0.95) - 1], 2),
    }


async def with_fixture(target: Target, fixture: Fixture, run) -> dict:
    db = await asyncpg.connect(target.dsn)
    try:
        await populate(db, fixture)
        try:
            async with httpx.AsyncClient(base_url=target.url, timeout=5) as client:
                return await run(client, db)
        finally:
            await db.execute(
                "DELETE FROM users WHERE id = ANY($1::uuid[])",
                [fixture.id("owner"), fixture.id("other")],
            )
    finally:
        await db.close()


async def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--python-url", default="http://127.0.0.1:18451")
    parser.add_argument("--rust-url", default="http://127.0.0.1:18452")
    parser.add_argument("--backend", choices=("python", "rust", "both"), default="both")
    parser.add_argument("--benchmark-pid", type=int)
    parser.add_argument("--rounds", type=int, default=200)
    options = parser.parse_args()
    secret = os.environ["GLYPHLOG_PARITY_SECRET"]
    backends = ("python", "rust") if options.backend == "both" else (options.backend,)
    targets = [
        Target(getattr(options, f"{name}_url"), os.environ[f"GLYPHLOG_PARITY_{name.upper()}_DSN"])
        for name in backends
    ]
    if len(targets) == 2 and (targets[0].dsn == targets[1].dsn or targets[0].url == targets[1].url):
        parser.error("La paridad requiere dos servidores y dos bases independientes")
    if options.benchmark_pid is not None:
        if len(targets) != 1 or options.rounds < 20:
            parser.error("El benchmark exige un backend y al menos 20 rondas")
        fixture = Fixture(uuid4(), 1)

        async def run(client, _db):
            return await benchmark(client, fixture, secret, options.rounds, options.benchmark_pid)

        print(json.dumps(await with_fixture(targets[0], fixture, run)))
        return

    namespace = uuid4()
    for seed in (1, 4, 11):
        fixture = Fixture(namespace, seed)

        async def run(client, db):
            return await exercise(client, db, fixture, secret)

        snapshots = [await with_fixture(target, fixture, run) for target in targets]
        if len(snapshots) == 2:
            for name in sorted(snapshots[0].keys() | snapshots[1].keys()):
                before, after = (snapshot.get(name) for snapshot in snapshots)
                assert before == after, (seed, name, before, after)
        print(f"Semilla {seed}: {len(snapshots[0])} comprobaciones en {', '.join(backends)}")


if __name__ == "__main__":
    asyncio.run(main())
