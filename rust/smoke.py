"""Run against the compiled binary in a disposable directory, without global trust changes."""
import http.client
import base64
import hashlib
import json
import os
import re
from pathlib import Path
import socket
import ssl
import subprocess
import sys
import tempfile
import time

binary = Path(sys.argv[1]).resolve()
index = Path(__file__).resolve().parents[1] / "docs/API.zh-CN.md"
routes = set(re.findall(r"^\| (GET|POST|PATCH|PUT|DELETE) \| `([^`]+)`", index.read_text(encoding="utf-8-sig"), re.M))
assert len(routes) == 81
covered = set()
with tempfile.TemporaryDirectory() as tmp:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env = dict(os.environ, AKV_DATA_DIR=tmp, AKV_PORT=str(port))
    env.pop("AKV_PUBLIC_ORIGIN", None)
    env.pop("AKV_IDENTITY_HEADER", None)
    cert = Path(tmp, "localhost.pem")
    for attempt in range(2):
        server = subprocess.Popen([binary], env=env)
        try:
            for _ in range(200):
                if server.poll() is not None:
                    raise RuntimeError("Server exited early")
                if cert.exists():
                    try:
                        ctx = ssl.create_default_context(cafile=str(cert))
                        break
                    except ssl.SSLError:
                        pass
                time.sleep(.05)
            else:
                raise TimeoutError("Certificate unavailable")
            token = None

            def call(method, path, value=None, status=200):
                conn = http.client.HTTPSConnection("127.0.0.1", port, context=ctx, timeout=90)
                headers = {"Content-Type": "application/json"}
                if path.startswith("/msi/token?"):
                    headers["X-IDENTITY-HEADER"] = "local-akv-identity-header"
                elif token:
                    headers["Authorization"] = "Bearer " + token
                body = json.dumps(value if isinstance(value, dict) else {"value": value}) if value else None
                conn.request(method, path if "?" in path else path + "?api-version=7.4", body, headers)
                res = conn.getresponse()
                data = res.read()
                conn.close()
                assert res.status == status, (path, res.status)
                if status < 300:
                    actual = path.split("?")[0]
                    matches = [(verb, template) for verb, template in routes
                               if method == verb and re.fullmatch(re.sub(r"\{[^}]+\}", "[^/]+", template), actual)]
                    if matches:
                        covered.add(min(matches, key=lambda pair: pair[1].count("{")))
                if status in (200, 202):
                    return data.decode() if path in ("/token","/") else json.loads(data)

            for _ in range(100):
                try:
                    token = call("GET", "/token")
                    break
                except ConnectionRefusedError:
                    time.sleep(.05)
            assert token
            assert call("GET", "/msi/token?api-version=2019-08-01")["access_token"] == token
            assert call("GET", "/")
            for prefix in ["/local", "/local/v2.0"]:
                assert call("GET", prefix + "/.well-known/openid-configuration")["issuer"]
            assert call("POST","/local/oauth2/token")["access_token"] == token
            discovery = call("GET", "/common/discovery/instance")
            assert f"localhost:{port}" in discovery["tenant_discovery_endpoint"]
            assert call("POST", "/local/oauth2/v2.0/token")["access_token"] == token
            assert call("GET", "/local/discovery/v2.0/keys") == {"keys": []}
            path = "/secrets/demo"
            if attempt == 0:
                original = cert.read_bytes()
                duplicate = subprocess.run([binary], env=env, capture_output=True, timeout=10)
                assert duplicate.returncode != 0
                token = None
                call("GET", path, status=401)
                token = call("GET", "/token")
                first = call("PUT", path, "first")["id"].split("/")[-1]
                call("PUT", path, "second")
                rows = call("GET", path + "/versions")["value"]
                assert len(rows) == 2 and all("value" not in r for r in rows)
                call("DELETE", path)
                call("GET","/deletedsecrets/demo")
                call("GET","/deletedsecrets")
                call("GET", path, status=404)
                call("PUT", path, "blocked", 409)
                call("POST", "/deletedsecrets/demo/recover")
            else:
                assert cert.read_bytes() == original
                assert call("GET", path)["value"] == "second"
                assert call("GET", path + "/" + first)["value"] == "first"
                call("PUT", path, "third")
                assert call("GET","/secrets")["value"]
                latest = call("GET", path)["id"].split("/")[-1]
                call("PATCH", path + "/" + latest, {
                    "attributes": {"enabled": False}, "tags": {"env": "dev"},
                    "contentType": "text/plain"
                })
                saved = call("GET", path)
                assert saved["attributes"]["enabled"] is False
                assert saved["tags"] == {"env": "dev"}
                assert saved["contentType"] == "text/plain"
                backup = call("POST", path + "/backup")["value"]
                call("POST", "/secrets/restore", backup, 409)
                call("DELETE", path)
                call("DELETE", "/deletedsecrets/demo", status=204)
                call("POST", "/secrets/restore", backup[1:], 400)
                call("POST", "/secrets/restore", backup)
                assert call("GET", path) == saved
                assert call("GET", path + "/" + first)["value"] == "first"
                page = call("GET", path + "/versions?maxresults=1&api-version=7.4")
                assert len(page["value"]) == 1 and "nextLink" in page
                count = 1
                while "nextLink" in page:
                    prefix = f"https://localhost:{port}"
                    assert page["nextLink"].startswith(prefix)
                    page = call("GET", page["nextLink"][len(prefix):])
                    count += len(page["value"])
                    assert count <= 3
                assert count == 3
                def enc(b):
                    return base64.urlsafe_b64encode(b).decode().rstrip("=")

                key = "/keys/demo-key"
                generated = call("POST", key+"/create", {"kty":"RSA","key_size":2048})
                public = generated["key"]
                assert not set(public).intersection({"p","q","d","dp","dq","qi"})
                version = public["kid"].split("/")[-1]
                assert call("GET",key)["key"] == public
                assert call("GET", key+"/"+version)["key"] == public
                call("PUT", "/keys/public", {"key":public})
                assert len(call("GET", "/keys")["value"]) == 2
                assert len(call("GET", key+"/versions")["value"]) == 1
                for op, reverse in [("encrypt","decrypt"),("wrapkey","unwrapkey")]:
                    for alg in ["RSA-OAEP-256","RSA-OAEP","RSA1_5"]:
                        msg = {"alg":alg,"value":enc(b"test")}
                        encrypted = call("POST", "/keys/public/"+op, msg)["value"]
                        assert call("POST",key+"/"+version+"/"+reverse,{"alg":alg,"value":encrypted})["value"] == msg["value"]
                        encrypted = call("POST",key+"/"+version+"/"+op,msg)["value"]
                        assert call("POST",key+"/"+reverse,{"alg":alg,"value":encrypted})["value"] == msg["value"]
                for alg in ["RS256","PS256","RS384","PS384","RS512","PS512"]:
                    digest = hashlib.new("sha"+alg[2:],b"test").digest()
                    sig = call("POST",key+"/sign",{"alg":alg,"value":enc(digest)})["value"]
                    check = {"alg":alg,"digest":enc(digest),"value":sig}
                    assert call("POST","/keys/public/verify",check)["value"]
                    check["value"] = call("POST",key+"/"+version+"/sign",{"alg":alg,"value":enc(digest)})["value"]
                    assert call("POST",key+"/"+version+"/verify",check)["value"]
                    check["digest"] = enc(bytes(len(digest)))
                    assert not call("POST",key+"/verify",check)["value"]
                assert call("POST",key+"/"+version+"/release",{"target":"local"})["value"]
                call("PATCH",key,{"attributes":{"enabled":False}})
                call("POST",key+"/sign",{"alg":"RS256","value":enc(bytes(32))},403)
                call("PATCH",key+"/"+version,{"attributes":{"enabled":True}})
                policy = {"attributes":{"expiryTime":"P90D"}}
                call("PUT",key+"/rotationpolicy",policy)
                assert call("GET",key+"/rotationpolicy")["attributes"]["expiryTime"] == "P90D"
                blob = call("POST",key+"/backup")
                call("DELETE",key)
                assert len(call("GET","/deletedkeys")["value"]) == 1
                call("GET","/deletedkeys/demo-key")
                call("POST","/deletedkeys/demo-key/recover")
                call("DELETE",key)
                call("DELETE","/deletedkeys/demo-key",status=204)
                assert call("POST","/keys/restore",blob)["key"] == public
                assert len(call("POST","/rng",{"count":12})["value"]) == 16
                call("POST","/rng",{"count":129},400)
                cert_path = "/certificates/site"
                spec = {"policy":{"issuer":{"name":"Self"},"x509_props":{"subject":"CN=localhost, O=Demo","sans":{"dns_names":["localhost"]}}}}
                op = call("POST",cert_path+"/create",spec,202)
                assert op["status"] == "inProgress"
                for stage in ("pending","completed"):
                    assert call("GET",cert_path+"/"+stage)["status"] == "completed"
                issued = call("GET",cert_path)
                ver = issued["id"].split("/")[-1]
                assert call("GET",cert_path+"/"+ver)["cer"] == issued["cer"]
                assert call("GET","/keys/site")["managed"]
                pfx = call("GET","/secrets/site")
                assert pfx["managed"] and pfx["id"] == issued["sid"]
                imported = call("POST","/certificates/duplicate/import",{"value":pfx["value"]})
                assert imported["cer"] == issued["cer"]
                call("POST",cert_path+"/pending/merge",{"x5c":[issued["cer"]]},202)
                assert len(call("GET",cert_path+"/versions")["value"]) == 2
                assert len(call("GET","/certificates")["value"]) == 2
                call("PATCH",cert_path+"/"+ver,{"tags":{"stage":"old"}})
                call("PATCH",cert_path,{"tags":{"stage":"current"}})
                call("PATCH",cert_path+"/policy",{"issuer":{"name":"Local"}})
                assert call("GET",cert_path+"/policy")["issuer"]["name"] == "Local"
                issuer = "/certificates/issuers/Local"
                call("PUT",issuer,{"provider":"demo"})
                call("PATCH",issuer,{"provider":"demo2"})
                assert call("GET",issuer)["provider"] == "demo2"
                call("DELETE",issuer)
                contacts = "/certificates/contacts"
                call("PUT",contacts,{"contacts":[{"email":"team@example.invalid"}]})
                assert len(call("GET",contacts)["contacts"]) == 1
                call("DELETE",contacts)
                blob = call("POST",cert_path+"/backup")
                deleted = "/deletedcertificates/site"
                call("DELETE",cert_path)
                call("GET",deleted)
                call("GET",deleted+"/pending")
                assert len(call("GET","/deletedcertificates")["value"]) == 1
                for kind in ["keys","secrets"]:
                    call("GET","/"+kind+"/site",status=404)
                    assert call("GET","/deleted"+kind+"/site")["managed"]
                    assert not call("GET","/deleted"+kind)["value"]
                call("POST",deleted+"/recover")
                call("POST",deleted+"/recover/pending")
                call("DELETE",cert_path)
                call("DELETE",deleted,status=204)
                call("POST","/certificates/restore",blob)
                assert call("GET","/secrets/site/"+ver)["value"] == pfx["value"]
                assert call("GET","/keys/site/"+ver)["key"]["kid"] == issued["kid"]
                assert call("GET",cert_path+"/"+ver)["tags"]["stage"] == "old"
        finally:
            server.terminate()
            server.wait(timeout=10)
assert covered == routes, sorted(routes - covered)
print(f"{len(covered)} HTTP routes returned expected success statuses. Lifecycle and restart assertions passed.")
