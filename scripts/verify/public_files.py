"""See public-files.yml."""
import collections, hashlib, io, json, os, re, subprocess, tempfile, zipfile
from pathlib import Path

REPO = os.environ["GITHUB_REPOSITORY"]
PAT = {
    "gmail address": rb"[A-Za-z0-9][A-Za-z0-9._%+-]{1,40}@(?:gmail|googlemail)\.com",
    "other mail address": rb"[A-Za-z0-9][A-Za-z0-9._%+-]{1,40}@(?:outlook|hotmail|icloud|yahoo)\.com",
    "google token": rb"ya29\.[\w-]{30,}|1//0[\w-]{30,}",
    "google secret": rb"GOCSPX-[\w-]{20,}",
    "google client": rb"\d{9,}-[a-z0-9]{28,}\.apps\.googleusercontent\.com",
    "calendar link": rb"(?:/|%2F)private-[0-9a-f]{24,}",
    "github token": rb"gh[pousr]_[A-Za-z0-9]{36}|github_pat_\w{40,}",
    "private key": rb"BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY",
}
PAT = {k: re.compile(v) for k, v in PAT.items()}
hits, files, size = collections.defaultdict(set), 0, 0


def api(path):
    r = subprocess.run(["gh", "api", f"repos/{REPO}/{path}"], capture_output=True)
    if r.returncode:
        raise OSError(r.stderr.decode()[:120])
    return r.stdout


def look(where, data):
    global files, size
    files, size = files + 1, size + len(data)
    for kind, p in PAT.items():
        for m in set(p.findall(data)):
            hits[kind, f"{chr(m[0])}* {len(m)} {hashlib.sha256(m.lower()).hexdigest()[:10]}"].add(where)


def unzip(where, data):
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        for n in z.namelist():
            if n.endswith("/"):
                continue
            d = z.read(n)
            look(f"{where}/{Path(n).name}", d)
            if re.search(r"\.(exe|deb|AppImage|msix|dmg|zip|gz|nupkg)$", n):
                with tempfile.TemporaryDirectory() as t:
                    f = Path(t) / "f"
                    f.write_bytes(d)
                    subprocess.run(["7z", "x", "-y", f"-o{t}/x", str(f)], capture_output=True, timeout=300)
                    for g in Path(t, "x").rglob("*"):
                        if g.is_file() and not g.is_symlink():
                            look(f"{where}/{Path(n).name}/{g.name}", g.read_bytes())


arts = []
for page in range(1, 20):
    got = json.loads(api(f"actions/artifacts?per_page=100&page={page}"))["artifacts"]
    arts += [a for a in got if not a["expired"]]
    if len(got) < 100:
        break
by = collections.defaultdict(list)
for a in arts:
    by[re.sub(r"-0\.3\.\d+$", "", a["name"])].append(a)
MANY = {"demo-check": 40, "appimage": 4, "aru-linux": 6, "aru-macos": 10, "aru-windows": 20, "store-package": 12, "aru-pdb": 3}
for name, all_ in sorted(by.items()):
    n = MANY.get(name, 100)
    some = all_[:: max(1, -(-len(all_) // n))]
    bad = 0
    for a in some:
        try:
            unzip(f"{name}#{a['id']}", api(f"actions/artifacts/{a['id']}/zip"))
        except Exception as e:
            bad += 1
            print("  not read:", name, a["id"], type(e).__name__, str(e)[:80])
    print(f"{name}: {len(some) - bad} of {len(all_)} read", flush=True)
# Logs: every workflow's newest and oldest runs, and some between.
runs = collections.defaultdict(list)
for page in range(1, 11):
    for r in json.loads(api(f"actions/runs?status=completed&per_page=100&page={page}"))["workflow_runs"]:
        runs[r["name"]].append(r["id"])
for wf in json.loads(api("actions/workflows?per_page=100"))["workflows"]:
    total = json.loads(api(f"actions/workflows/{wf['id']}/runs?status=completed&per_page=1"))["total_count"]
    if total > 1:
        last = json.loads(api(f"actions/workflows/{wf['id']}/runs?status=completed&per_page=3&page={min(total, 1000) // 3}"))["workflow_runs"]
        runs[wf["name"]] += [r["id"] for r in last]
for name, ids in sorted(runs.items()):
    some = ids[:: max(1, -(-len(ids) // 6))]
    bad = 0
    for i in some:
        try:
            unzip(f"log:{name}#{i}", api(f"actions/runs/{i}/logs"))
        except Exception:
            bad += 1
    print(f"log {name}: {len(some) - bad} of {len(ids)} listed read", flush=True)
try:
    for c in json.loads(api("actions/caches?per_page=100"))["actions_caches"]:
        print("cache", c["key"][:60], c["size_in_bytes"] // 1_000_000, "MB", c["ref"])
except OSError as e:
    print("caches:", e)
print(f"{files} files, {size // 1_000_000} MB")
for (kind, what), where in sorted(hits.items(), key=lambda h: (h[0][0], -len(h[1]))):
    print(f"{kind}: {what} in {len(where)}: {', '.join(sorted(where)[:4])}"[:330])
