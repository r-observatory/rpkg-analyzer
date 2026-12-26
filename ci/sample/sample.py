"""One part of the comparison: fetches packages, reads each with the build before the change and the new one, and says which
fields of which records differ. Nothing of a package is run.
python3 -I sample.py <part> <parts> <how many at random> <old build> <new build> <out folder>"""
import collections, concurrent.futures as cf, gzip, io, json, os, random, re, resource, shutil, subprocess, sys, tarfile, tempfile, time, urllib.error, urllib.request
part, parts, many = map(int, sys.argv[1:4]); builds = {"old": sys.argv[4], "new": sys.argv[5]}; out = sys.argv[6]
CRAN = "https://cloud.r-project.org/src/contrib/"; here = os.path.dirname(os.path.abspath(__file__))
os.makedirs(out, exist_ok=True); trees = tempfile.mkdtemp()


def get(url):
    for wait in (5, 20, 0):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0 (compatible; source sample)"}), timeout=180) as r:
                return r.read()
        except urllib.error.HTTPError as e:
            if e.code == 404: return None
        except Exception as e:
            print(url.rsplit("/", 1)[1], e, flush=True)
        time.sleep(wait)


def unpack(data, to):
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:*") as t:
        for m in t:
            bits = m.name.split("/")
            if not m.isfile() or len(bits) < 2 or ".." in bits or m.name.startswith("/"): continue
            at = os.path.join(to, *bits[1:]); os.makedirs(os.path.dirname(at), exist_ok=True)
            with open(at, "wb") as f: f.write(t.extractfile(m).read())


def read(build, folder):
    start = time.time()
    try: r = subprocess.run([build, folder, "--input-kind", "release"], capture_output=True, timeout=300)
    except subprocess.TimeoutExpired: return None, 300.0
    took = time.time() - start
    return ([json.loads(l) for l in r.stdout.decode("utf-8", "replace").splitlines()] if r.returncode == 0 else None), took


def differ(a, b, at, found):
    """Each place where two values differ, by the names on the way to it, list places as []."""
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b)): differ(a.get(k), b.get(k), f"{at}.{k}", found)
    elif isinstance(a, list) and isinstance(b, list) and len(a) == len(b) and any(isinstance(x, dict) for x in a + b):
        for x, y in zip(a, b): differ(x, y, at + "[]", found)
    elif a != b: found[at].append([str(a)[:160], str(b)[:160]])


chosen = [tuple(l.split()) for l in open(os.path.join(here, "chosen.txt"))]
index = gzip.decompress(get(CRAN + "PACKAGES.gz")).decode()
now = sorted({(m[1], m[2]) for m in re.finditer(r"^Package: (\S+)\nVersion: (\S+)$", index, re.M)})
chosen += [("random", *x) for x in random.Random(61226).sample(now, many)]
groups = collections.defaultdict(set)
for g, p, v in chosen: groups[p, v].add(g)
mine = sorted(groups)[part::parts]; missing = []


def one(key):
    p, v = key; name = f"{p}_{v}"; folder = os.path.join(trees, name)
    data = get(f"{CRAN}{name}.tar.gz") or get(f"{CRAN}Archive/{p}/{name}.tar.gz")
    try: unpack(data, folder)
    except Exception: missing.append(name); return None
    got = {k: read(b, folder) for k, b in builds.items()}
    shutil.rmtree(folder, ignore_errors=True)
    d = {"package": name, "groups": sorted(groups[key]), "seconds": [round(got[k][1], 2) for k in ("old", "new")]}
    if got["old"][0] is None or got["new"][0] is None: d["stopped"] = [k for k in got if got[k][0] is None]; return d
    recs = {}
    for k in got:
        recs[k] = collections.defaultdict(list)
        for x in got[k][0]: recs[k][x["rec"]].append(x)
    found = collections.defaultdict(list)
    for r in sorted(set(recs["old"]) | set(recs["new"])):
        a, b = recs["old"][r], recs["new"][r]
        if len(a) != len(b): found[r + " (number)"].append([len(a), len(b)]); continue
        for x, y in zip(a, b): differ(x, y, r, found)
    found.pop("summary.analyzer_version", None)
    d["n"] = {k: len(x) for k, x in found.items()}; d["fields"] = {k: x[:6] for k, x in found.items()}
    return d


with cf.ThreadPoolExecutor(4) as pool, gzip.open(os.path.join(out, f"part-{part}.jsonl.gz"), "wt") as f:
    done = [d for d in pool.map(one, mine) if d]
    for d in done: f.write(json.dumps(d) + "\n")
print(len(done), "packages read; not found:", len(missing), missing[:20])
