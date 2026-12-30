"""Generate matching Keycloak and Atlas configuration for the isolated OIDC test."""

import json
from pathlib import Path

ISSUER = "https://127.0.0.1:38444/realms/atlas"
CALLBACK = "https://localhost:38443/auth/callback"
SUBJECTS = {
    "alice": "00000000-0000-4000-8000-000000000001",
    "bob": "00000000-0000-4000-8000-000000000002",
    "unmapped": "00000000-0000-4000-8000-000000000003",
}


def audience(client_id):
    return {
        "name": f"audience-{client_id}",
        "protocol": "openid-connect",
        "protocolMapper": "oidc-audience-mapper",
        "config": {
            "included.client.audience": client_id,
            "access.token.claim": "true",
            "id.token.claim": "false",
            "introspection.token.claim": "true",
        },
    }


def public_client(client_id, browser):
    return {
        "clientId": client_id,
        "protocol": "openid-connect",
        "publicClient": True,
        "standardFlowEnabled": browser,
        "directAccessGrantsEnabled": not browser,
        "redirectUris": [CALLBACK] if browser else [],
        "attributes": {"pkce.code.challenge.method": "S256"} if browser else {},
        # Keycloak can require the introspecting client in the access token's
        # audience. Only the requesting client sets a role limit in Atlas.
        "protocolMappers": [audience(client_id), audience("atlas-introspection")],
    }


def user(name, subject):
    return {
        "id": subject,
        "username": name,
        "enabled": True,
        "firstName": name.title(),
        "lastName": "Local",
        "email": f"{name}@example.invalid",
        "emailVerified": True,
        "credentials": [
            {"type": "password", "value": "${TEST_PASSWORD}", "temporary": False}
        ],
    }


# Keycloak resolves the environment references when it imports the realm.
REALM = {
    "realm": "atlas",
    "enabled": True,
    "sslRequired": "none",
    "accessTokenLifespan": 20,
    "ssoSessionIdleTimeout": 10800,
    "ssoSessionMaxLifespan": 14400,
    "revokeRefreshToken": True,
    "refreshTokenMaxReuse": 0,
    "eventsEnabled": True,
    "enabledEventTypes": ["LOGIN", "REFRESH_TOKEN", "REFRESH_TOKEN_ERROR"],
    "clients": [
        {
            "clientId": "atlas-introspection",
            "protocol": "openid-connect",
            "clientAuthenticatorType": "client-secret",
            "secret": "${INTROSPECTION_SECRET}",
            "publicClient": False,
            "standardFlowEnabled": False,
            "directAccessGrantsEnabled": False,
        },
        public_client("atlas-studio", browser=True),
        public_client("atlas-api", browser=False),
    ],
    "users": [user(name, subject) for name, subject in SUBJECTS.items()],
}

REGISTRY = f"""[oidc]
issuer = "{ISSUER}"
introspection_endpoint = "{ISSUER}/protocol/openid-connect/token/introspect"
client_id = "atlas-introspection"
client_secret_file = "introspection.key"
audiences = {{ atlas-studio = "reader", atlas-api = "writer" }}

[principals.alice]
oidc_subject = "{SUBJECTS["alice"]}"
role = "writer"

[principals.bob]
oidc_subject = "{SUBJECTS["bob"]}"
role = "reader"

[principals.studio-probe]
role = "reader"
token_files = ["probe.key"]
"""

if __name__ == "__main__":
    Path("/import/atlas-realm.json").write_text(json.dumps(REALM), encoding="utf-8")
    Path("/auth/tokens.toml").write_text(REGISTRY, encoding="utf-8")
