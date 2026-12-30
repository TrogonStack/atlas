import os
import runpy
import signal
import subprocess
from pathlib import Path

runpy.run_path("/realm.py", run_name="__main__")
for name, variable in [
    ("introspection", "INTROSPECTION_SECRET"),
    ("probe", "PROBE_KEY"),
]:
    path = Path("/auth", name + ".key")
    path.write_text(os.environ.pop(variable))
    path.chmod(0o400)
    os.chown(path, 100, 101)


def openssl(*args):
    subprocess.run(["openssl", *args], check=True, stderr=subprocess.DEVNULL)


os.chdir("/tls")
openssl(
    "req",
    "-x509",
    "-newkey",
    "rsa:2048",
    "-nodes",
    "-days",
    "2",
    "-addext",
    "keyUsage=critical,keyCertSign,cRLSign",
    "-subj",
    "/CN=Atlas local test CA",
    "-keyout",
    "/dev/shm/ca.key",
    "-out",
    "ca.pem",
)
openssl(
    "req",
    "-newkey",
    "rsa:2048",
    "-nodes",
    "-subj",
    "/CN=localhost",
    "-addext",
    "subjectAltName=DNS:localhost,IP:127.0.0.1",
    "-keyout",
    "local.key",
    "-out",
    "local.csr",
)
openssl(
    "x509",
    "-req",
    "-in",
    "local.csr",
    "-CA",
    "ca.pem",
    "-CAkey",
    "/dev/shm/ca.key",
    "-copy_extensions",
    "copy",
    "-days",
    "2",
    "-out",
    "local.pem",
)
Path("/dev/shm/ca.key").unlink()
Path("/ready").touch()
signal.pause()
