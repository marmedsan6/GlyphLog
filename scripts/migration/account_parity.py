"""Compara el contrato de cuenta sobre HTTP y bases PostgreSQL desechables."""

import asyncio
import hashlib
import os
import re
import time
from datetime import datetime, timedelta, timezone
from typing import Any
from uuid import UUID, uuid4

import asyncpg
import bcrypt
import httpx
import jwt
from collection_parity import Probe
from entries_parity import Fixture, Target, access_token, with_fixture

AUTH = "/api/v1/auth"
DEVICES = "/api/v1/devices/"
PASSWORD = "a" * 71 + "é" + "final"


async def credentials(
    probe: Probe,
    db: asyncpg.Connection,
    fixture: Fixture,
    secret: str,
    email: str,
    google_status: int,
) -> tuple[str, UUID]:
    async def auth(label: str, route: str, status: int, **body: Any) -> dict[str, Any]:
        return await probe.request(
            label, "POST", f"{AUTH}/{route}", status, anonymous=True, json=body
        )

    await auth("register-validation", "register", 422, email="invalid", password="   ")
    await auth("register-missing", "register", 422)
    await auth("register-types", "register", 422, email=None, password=123)
    await auth("register-domain", "register", 422, email="x@example.test", password=PASSWORD)
    await auth("register-long-password", "register", 422, email=email, password="α" * 129)
    await auth("register-short-password", "register", 422, email=email, password="α" * 7)
    response = await auth(
        "register", "register", 201, email=f"  {email.upper()}  ", password=PASSWORD
    )
    assert response["user"]["email"] == email
    user_id = UUID(response["user"]["id"])
    assert user_id.version == 4
    row = await db.fetchrow("SELECT * FROM users WHERE id=$1", user_id)
    assert row["email"] == email
    assert row["created_at"] == row["updated_at"]
    assert re.fullmatch(r"\$2b\$12\$.{53}", row["hashed_password"])
    assert bcrypt.checkpw(PASSWORD.encode()[:72], row["hashed_password"].encode())
    probe.snapshots["db-register"] = [
        row[key]
        for key in ("email", "provider", "provider_id", "username", "avatar_filename", "bio")
    ]
    await auth("register-duplicate", "register", 409, email=email, password=PASSWORD)

    login = await auth("login", "login", 200, email=email.upper(), password=PASSWORD)
    await auth("login-bad", "login", 401, email=email, password="")
    await auth("login-nonexistent", "login", 401, email=f"x{email}", password=PASSWORD)
    owner_email = f"existing-{fixture.id('owner').hex}@example.com"
    python_hash = bcrypt.hashpw(PASSWORD.encode()[:72], bcrypt.gensalt(rounds=4)).decode()
    await db.execute(
        "UPDATE users SET email=$2, hashed_password=$3 WHERE id=$1",
        fixture.id("owner"),
        owner_email,
        python_hash,
    )
    existing = await auth("login-python-hash", "login", 200, email=owner_email, password=PASSWORD)
    await auth("login-validation", "login", 422, email="invalid")

    await auth("google-validation", "google", 422, id_token=False)
    await auth("google-malformed", "google", google_status, id_token="malformed")
    assert await db.fetchval("SELECT count(*) FROM users WHERE email = $1", email) == 1

    for label, payload, subject in (
        ("register", response, user_id),
        ("login", login, user_id),
        ("login-python-hash", existing, fixture.id("owner")),
    ):
        token = payload["access_token"]
        claims = jwt.decode(token, secret, algorithms=["HS256"])
        assert set(claims) == {"sub", "exp", "iat"} and claims["sub"] == str(subject)
        assert abs(time.time() - claims["iat"]) < 30 and claims["exp"] - claims["iat"] == 42 * 60
        probe.snapshots[label][2] = {**payload, "access_token": "<jwt>"}
    probe.snapshots["register"][2]["user"] = {**response["user"], "id": "<uuid>"}
    return response["access_token"], user_id


async def devices(
    probe: Probe,
    db: asyncpg.Connection,
    fixture: Fixture,
    secret: str,
    jwt_token: str,
    user_id: UUID,
) -> None:
    async def req(
        label: str, method: str, suffix: str, status: int, **kwargs: Any
    ) -> dict[str, Any]:
        return await probe.request(label, method, DEVICES + suffix, status, **kwargs)

    async def seed_device(
        label: str,
        *,
        code: str | None = None,
        user: UUID | None = None,
        revoked: bool = False,
        expired: bool = False,
    ) -> None:
        now = datetime.now(timezone.utc)
        await db.execute(
            """INSERT INTO device_tokens
               (id,user_id,device_name,token_hash,is_revoked,expires_at,pairing_code,pairing_expires_at)
               VALUES($1,$2,$3,$4,$5,$6,$7,$8)""",
            fixture.id(label),
            user or user_id,
            label,
            hashlib.sha256(fixture.token(label).encode()).hexdigest(),
            revoked,
            now + timedelta(days=-1 if expired else 90),
            code,
            None if code is None else now + timedelta(minutes=-1 if expired else 5),
        )

    async def pair(label: str) -> tuple[str, UUID, str]:
        response = await req(label, "POST", "pair", 201)
        code = response["pairing_code"]
        assert re.fullmatch("[0-9A-F]{6}", code)
        row = await db.fetchrow("SELECT * FROM device_tokens WHERE pairing_code=$1", code)
        assert (row["user_id"], row["device_name"], row["is_revoked"], row["last_used_at"]) == (
            user_id,
            "Pendiente de activación",
            False,
            None,
        )
        assert row["created_at"] == row["updated_at"] and re.fullmatch(
            "[0-9a-f]{64}", row["token_hash"]
        )
        assert row["expires_at"] - row["pairing_expires_at"] == timedelta(days=90, minutes=-5)
        probe.snapshots[label][2] = {**response, "pairing_code": "<hex>"}
        return code, row["id"], row["token_hash"]

    async def activate(label: str, code: str, name: str, device_id: UUID, old_hash: str) -> str:
        response = await req(
            label,
            "POST",
            "activate",
            200,
            anonymous=True,
            json={"pairing_code": code.lower(), "device_name": name},
        )
        token = response["device_token"]
        assert re.fullmatch("dt_[0-9a-f]{64}", token)
        assert UUID(response["device_id"]) == device_id and device_id.version == 4
        row = await db.fetchrow("SELECT * FROM device_tokens WHERE id=$1", device_id)
        assert row["user_id"] == user_id and row["device_name"] == name.strip()
        assert [row[key] for key in ("pairing_code", "pairing_expires_at", "last_used_at")] == [
            None
        ] * 3
        assert not row["is_revoked"] and row["updated_at"] >= row["created_at"]
        assert (
            abs(
                (
                    row["expires_at"] - datetime.now(timezone.utc) - timedelta(days=90)
                ).total_seconds()
            )
            < 10
        )
        assert (
            row["token_hash"] != old_hash
            and row["token_hash"] == hashlib.sha256(token.encode()).hexdigest()
        )
        probe.snapshots[label][2] = {**response, "device_id": "<uuid>", "device_token": "<token>"}
        return token

    await req("list-anonymous", "GET", "", 401, anonymous=True)
    await req("list-expired-jwt", "GET", "", 401, token=access_token(secret, user_id, expired=True))
    await req("list-foreign-jwt", "GET", "", 401, token=access_token(secret, uuid4()))
    redirect = await probe.client.get(DEVICES.rstrip("/") + "?fixture=1")
    assert redirect.status_code == 307
    path = httpx.URL(redirect.headers["location"]).raw_path
    assert path == b"/api/v1/devices/?fixture=1"
    probe.snapshots["list-redirect"] = [redirect.status_code, path]
    expired = f"X{fixture.seed:05}"
    await seed_device("expired-code", code=expired, expired=True, user=fixture.id("other"))
    await req(
        "activate-invalid", "POST", "activate", 422, json={"pairing_code": "a", "device_name": ""}
    )
    for attempt in range(2):
        await req(
            f"activate-expired-{attempt}",
            "POST",
            "activate",
            410,
            json={"pairing_code": expired, "device_name": "Chrome"},
        )
        assert not await db.fetchval(
            "SELECT is_revoked FROM device_tokens WHERE id=$1", fixture.id("expired-code")
        )
    code, device_id, old_hash = await pair("pair")
    assert await db.fetchval(
        "SELECT is_revoked FROM device_tokens WHERE id=$1", fixture.id("expired-code")
    )
    second = await pair("pair-pending")
    third = await pair("pair-revocable")
    await req("list-pending", "GET", "", 200)
    assert probe.snapshots["list-pending"][2] == {"devices": []}
    await req("revoke-pending", "DELETE", str(third[1]), 204)
    assert await db.fetchval("SELECT is_revoked FROM device_tokens WHERE id=$1", third[1])
    await req(
        "activate-revoked",
        "POST",
        "activate",
        404,
        json={"pairing_code": third[0], "device_name": "Chrome"},
    )
    await req(
        "activate-spaces-code",
        "POST",
        "activate",
        404,
        json={"pairing_code": f" {code}", "device_name": "Chrome"},
    )
    token = await activate("activate", code, "  Chrome 東京  ", device_id, old_hash)
    await req(
        "activate-used",
        "POST",
        "activate",
        404,
        json={"pairing_code": code, "device_name": "Chrome"},
    )
    await req(
        "activate-cleaned",
        "POST",
        "activate",
        404,
        json={"pairing_code": expired, "device_name": "Chrome"},
    )
    await req("list-device-token", "GET", "", 401, token=token)
    await req(
        "revoke-other",
        "DELETE",
        str(device_id),
        404,
        token=access_token(secret, fixture.id("other")),
    )
    await req("revoke-invalid-id", "DELETE", "invalid", 422)
    await req("revoke-invalid-shape", "DELETE", "1234-12", 422)
    await req("revoke-reserved-path", "DELETE", "pair", 422)
    await req("revoke-invalid-anonymous", "DELETE", "invalid", 401, anonymous=True)
    for index in range(4):
        await seed_device(f"active-{index}", expired=index == 0)
    await seed_device("account-revoked", revoked=True)
    await req("pair-quota", "POST", "pair", 409)
    await activate("activate-at-quota", second[0], "   ", second[1], second[2])
    listed = (await req("list-active-and-expired", "GET", "", 200))["devices"]
    assert [row["device_name"] for row in listed] == [
        "active-3",
        "active-2",
        "active-1",
        "active-0",
        "",
        "Chrome 東京",
    ]
    assert all(not row["is_revoked"] and row["last_used_at"] is None for row in listed)
    assert datetime.fromisoformat(listed[3]["expires_at"]) < datetime.now(timezone.utc)
    for row in listed:
        for field in ("expires_at", "created_at"):
            assert datetime.fromisoformat(row[field]).tzinfo is not None
            row[field] = "<timestamp>"
        if row["id"] in {str(device_id), str(second[1])}:
            row["id"] = "<uuid>"
    await probe.request("device-before-revoke", "GET", "/api/v1/entries/", 200, token=token)
    await req("revoke", "DELETE", str(device_id), 204, token=jwt_token)
    assert await db.fetchval("SELECT is_revoked FROM device_tokens WHERE id=$1", device_id)
    await req("revoke-again", "DELETE", str(device_id), 404)
    await probe.request("device-after-revoke", "GET", "/api/v1/entries/", 401, token=token)


async def check_limits(probe: Probe, email: str, google_status: int) -> None:
    # Las tres semillas ya usaron 6 altas, 12 logins y 3 intentos de Google.
    # Un cuerpo inválido sigue dando 422 incluso después de agotar la cuota.
    for route, consumed, expected, body in (
        ("register", 6, 409, {"email": email, "password": PASSWORD}),
        ("login", 12, 401, {"email": email, "password": ""}),
        ("google", 3, google_status, {"id_token": "malformed"}),
    ):
        for _ in range(int(os.environ["GLYPHLOG_PARITY_QUOTA"]) - consumed):
            assert (await probe.client.post(f"{AUTH}/{route}", json=body)).status_code == expected
        response = await probe.client.post(
            f"{AUTH}/{route}", json=body, headers={"X-Forwarded-For": "203.0.113.11"}
        )
        assert response.status_code == 429
        assert response.headers["retry-after"] == "60"
        probe.snapshots[f"{route}-quota"] = [429, response.headers["retry-after"], response.json()]
        await probe.request(
            f"{route}-invalid-at-quota", "POST", f"{AUTH}/{route}", 422, anonymous=True, json={}
        )


async def main() -> None:
    secret = os.environ["GLYPHLOG_PARITY_SECRET"]
    google_status = 401 if os.environ.get("GLYPHLOG_PARITY_GOOGLE_CLIENT_ID") else 503
    targets = [
        Target(f"http://127.0.0.1:{port}", os.environ[f"GLYPHLOG_PARITY_{name}_DSN"])
        for port, name in ((18451, "PYTHON"), (18452, "RUST"))
    ]
    assert targets[0].dsn != targets[1].dsn
    namespace = uuid4()
    for seed in (1, 4, 11):
        fixture = Fixture(namespace, seed)
        domain = "bücher.de" if seed == 4 else "example.com"
        email = f"account-{fixture.id('email').hex}@{domain}"

        async def run(client: httpx.AsyncClient, db: asyncpg.Connection) -> dict[str, Any]:
            probe = Probe(client, access_token(secret, fixture.id("owner")))
            try:
                token, user = await credentials(probe, db, fixture, secret, email, google_status)
                probe.web = token
                await devices(probe, db, fixture, secret, token, user)
                if seed == 11:
                    await check_limits(probe, email, google_status)
                return probe.snapshots
            finally:
                await db.execute("DELETE FROM users WHERE email=$1", email)

        before, after = [await with_fixture(target, fixture, run) for target in targets]
        for label in sorted(before.keys() | after.keys()):
            assert before.get(label) == after.get(label), (
                seed,
                label,
                before.get(label),
                after.get(label),
            )
        print(f"Semilla {seed}: {len(before)} comprobaciones de cuenta (Google {google_status})")


if __name__ == "__main__":
    asyncio.run(main())
