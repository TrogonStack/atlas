"""Run the isolated Studio login test from a clean Docker Compose project."""

import json
import os
import secrets
import socket
import ssl
import subprocess
import time
import urllib.parse
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
ISSUER = "https://127.0.0.1:38444/realms/atlas"
STUDIO = "https://localhost:38443"
env = os.environ.copy()
env["ATLAS_REVISION"] = subprocess.check_output(
    ["git", "rev-parse", "--short=8", "HEAD"], cwd=ROOT, text=True
).strip()
for key in ("INTROSPECTION_SECRET", "TEST_PASSWORD", "PROBE_KEY", "NATS_PASSWORD"):
    env[key] = secrets.token_hex(32)


def compose(*args, capture=False):
    return subprocess.run(
        ["docker", "compose", *args],
        cwd=HERE,
        check=True,
        env=env,
        stdout=subprocess.PIPE if capture else None,
    ).stdout


def ready(url, context):
    deadline = time.monotonic() + 360
    while time.monotonic() < deadline:
        try:
            with urllib.request.urlopen(url, context=context, timeout=3) as response:
                if response.status == 200:
                    return
        except OSError:
            pass
        time.sleep(1)
    raise RuntimeError(f"Service did not become ready: {url}")


def identity_checks(context):
    def rpc(method, data="{}"):
        return subprocess.run(
            [
                "grpcurl",
                "-plaintext",
                "-expand-headers",
                "-H",
                "authorization: Bearer ${ACCESS_TOKEN}",
                "-import-path",
                str(ROOT / "proto"),
                "-proto",
                "trogonatlas/api/v1alpha1/service.proto",
                "-d",
                data,
                "127.0.0.1:38445",
                "trogonatlas.api.v1alpha1.AtlasService/" + method,
            ],
            capture_output=True,
            check=False,
            env={**os.environ, "ACCESS_TOKEN": token},
            timeout=15,
        )

    for user, role in [("alice", "WRITER"), ("bob", "READER"), ("unmapped", None)]:
        grant = urllib.parse.urlencode(
            {
                "grant_type": "password",
                "client_id": "atlas-api",
                "username": user,
                "password": env["TEST_PASSWORD"],
                "scope": "openid",
            }
        ).encode()
        with urllib.request.urlopen(
            ISSUER + "/protocol/openid-connect/token",
            grant,
            context=context,
            timeout=10,
        ) as response:
            token = json.load(response)["access_token"]
        result = rpc("WhoAmI")
        if not role:
            assert b"Unauthenticated" in result.stderr, (
                "unmapped identity was not rejected"
            )
            print("Unmapped subject rejected.")
            continue
        assert result.returncode == 0, (
            f"WhoAmI failed for {user}: gRPC exit {result.returncode}"
        )
        me = json.loads(result.stdout)
        assert me["name"] == user and me["role"] == "ROLE_" + role
        write = rpc("CreateBranch", json.dumps({"name": "test-" + user}))
        if role == "WRITER":
            assert write.returncode == 0, f"writer denied: gRPC exit {write.returncode}"
        else:
            assert b"PermissionDenied" in write.stderr, "reader write was not denied"
        print(f"WhoAmI and CreateBranch verified for {user} ({role}).")


def main():
    for port in (38443, 38444, 38445):
        with socket.socket() as check:
            check.bind(("127.0.0.1", port))
    if compose("ps", "-aq", capture=True).strip():
        raise SystemExit(
            "The test project already exists. Stop it before starting another run."
        )
    try:
        compose("up", "-d", "identity", "nats", "proxy")
        ca = compose("exec", "-T", "local", "cat", "/tls/ca.pem", capture=True)
        context = ssl.create_default_context(cadata=ca.decode())
        ready(ISSUER + "/.well-known/openid-configuration", context)
        print("Keycloak discovery and TLS verified.")
        compose("up", "-d", "server", "studio")
        ready(STUDIO + "/-/readiness", context)
        identity_checks(context)

        def grants():
            log = compose("exec", "-T", "proxy", "cat", "/tmp/grants.log", capture=True)
            # The API token checks use direct grants, logged as "other".
            return [line for line in log.splitlines() if not line.startswith(b"other")]

        before = len(grants())
        subprocess.run(
            ["node", str(HERE / "browser.mjs")],
            check=True,
            env={**os.environ, "TEST_PASSWORD": env["TEST_PASSWORD"]},
            timeout=int(os.getenv("TEST_DURATION_SECONDS", "45")) + 120,
        )
        exchanges = grants()[before:]
        assert len(exchanges) >= 3 and exchanges[0] == b"login 200"
        assert set(exchanges[1:]) == {b"refresh 200"}
        print(f"Verified login and {len(exchanges) - 1} successful renewals.")
    finally:
        compose("down", "-v", "--timeout", "3")


if __name__ == "__main__":
    main()
