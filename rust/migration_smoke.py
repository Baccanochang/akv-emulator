"""Rehearse import + rollback on an offline EF Core database, never the live database."""
import hashlib
import http.client
import json
import os
from pathlib import Path
import socket
import sqlite3
import ssl
import subprocess
import sys
import tempfile
import time

binary = Path(sys.argv[1]).resolve()
source = Path(sys.argv[2]).resolve()
original = hashlib.sha256(source.read_bytes()).digest()
with tempfile.TemporaryDirectory() as work:
    copy = Path(work, "legacy.db")
    with sqlite3.connect(source.as_uri() + "?mode=ro", uri=True) as old:
        snapshot = sqlite3.connect(copy)
        old.backup(snapshot)
        snapshot.close()
    old.close()
    before = hashlib.sha256(copy.read_bytes()).digest()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env = dict(os.environ, AKV_DATA_DIR=work, AKV_PORT=str(port))
    cmd = [binary, "--import-dotnet", copy]
    subprocess.run(cmd, env=env, check=True)
    assert subprocess.run(cmd, env=env, capture_output=True).returncode != 0
    assert before == hashlib.sha256(copy.read_bytes()).digest()
    server = subprocess.Popen([binary], env=env)
    try:
        for _ in range(200):
            if Path(work, "localhost.pem").exists():
                time.sleep(.3)
                break
            time.sleep(.05)
        tls = ssl.create_default_context(cafile=str(Path(work, "localhost.pem")))
        def get(path):
            con = http.client.HTTPSConnection("127.0.0.1", port, context=tls, timeout=20)
            con.request("GET", path, headers={"Authorization": "Bearer akv-local"})
            res = con.getresponse()
            assert res.status == 200, res.status
            doc = json.loads(res.read())
            con.close()
            return doc

        source_db = sqlite3.connect(copy.as_uri() + "?mode=ro", uri=True)
        source_db.row_factory = sqlite3.Row
        target = sqlite3.connect(Path(work, "studio.sqlite3"))
        for table in ("Secrets", "Keys", "Certificates"):
            kind = table.lower()
            rows = source_db.execute(f"SELECT * FROM {table}").fetchall()
            count = target.execute("SELECT count(*) FROM secrets" if kind=="secrets" else
                "SELECT count(*) FROM assets WHERE kind=?", () if kind=="secrets" else (kind,)).fetchone()[0]
            assert count == len(rows)
            for row in rows:
                name, version = row["PersistedName"], row["PersistedVersion"]
                if row["Deleted"]:
                    get(f"/deleted{kind}/{name}")
                    continue
                doc = get(f"/{kind}/{name}/{version}")
                if kind == "secrets":
                    assert doc["value"] == row["Value"]
                if kind == "keys":
                    assert doc["key"]["n"] == json.loads(row["Key"])["n"]
                    assert "d" not in doc["key"]
                if kind == "certificates":
                    assert doc["cer"] == row["CertificateContents"]
                    for field, link in (("kid","KeyId"),("sid","SecretId")):
                        assert doc[field].split("/",3)[3] == row[link].split("/",3)[3]
                        assert get("/"+doc[field].split("/",3)[3])["managed"]
        target.close()
        source_db.close()
    finally:
        server.terminate()
        server.wait(timeout=10)
    rollback = sqlite3.connect(copy.as_uri() + "?mode=ro", uri=True)
    assert rollback.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
    rollback.close()
    assert hashlib.sha256(copy.read_bytes()).digest() == before
assert hashlib.sha256(source.read_bytes()).digest() == original
print("Imported counts, values, public keys, certificate links, rollback integrity and unchanged original passed")
