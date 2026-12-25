"""One part of the comparison: fetches packages, reads each with the build before the change and the new one, and asks R which
files are code, what they define and what calls what. Nothing of a package is run.
python3 -I sample.py <part> <parts> <how many at random> <old build> <new build> <out folder>"""
import collections, concurrent.futures as cf, gzip, io, json, os, random, re, subprocess, sys, tarfile, tempfile, time, urllib.error, urllib.request
part, parts, many = map(int, sys.argv[1:4]); builds = {"old": sys.argv[4], "new": sys.argv[5]}; out = sys.argv[6]
CRAN = "https://cloud.r-project.org/src/contrib/"; here = os.path.dirname(os.path.abspath(__file__))
os.makedirs(out, exist_ok=True); root = tempfile.mkdtemp(); trees = os.path.join(root, "packages"); os.mkdir(trees)
CODE = (".R", ".r", ".S", ".s", ".q", ".c", ".cc", ".cpp", ".h", ".f", ".f90", ".f95", ".rs", ".Rd", ".rd")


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


def signs(folder):
    s = collections.Counter()
    for d, _, files in os.walk(folder):
        for f in files:
            p = os.path.relpath(os.path.join(d, f), folder); b = p.split("/")
            if b[0] == "R":
                sub = len(b) > 2 and not (len(b) == 3 and b[1] in ("unix", "windows"))
                if sub or not re.fullmatch(r"[A-Za-z0-9].*\.[RrSsq]", b[-1], re.S): s["R/ other: " + ("subfolder" if sub else os.path.splitext(f)[1] or f[:12])] += 1
                elif b[-1][-2:] in (".q", ".s", ".S"): s["R/ " + b[-1][-2:]] += 1
                elif b[-1].endswith(".r"): s["R/ .r"] += 1
            if f.endswith(".q"): s[".q anywhere"] += 1
            if re.search(r"\.[RrSs]tex$", f): s["tex vignette"] += 1
            if b[0] == "tests" and f.endswith(".Rin"): s[".Rin"] += 1
            if f in ("DESCRIPTION", "NAMESPACE") or f.endswith(CODE):
                try: open(os.path.join(d, f), encoding="utf-8", newline="").read()
                except UnicodeDecodeError: s["not UTF-8"] += 1
    return s


chosen = [tuple(l.split()) for l in open(os.path.join(here, "chosen.txt"))]
index = gzip.decompress(get(CRAN + "PACKAGES.gz")).decode()
now = sorted({(m[1], m[2]) for m in re.finditer(r"^Package: (\S+)\nVersion: (\S+)$", index, re.M)})
chosen += [("random", *x) for x in random.Random(61225).sample(now, many)]
groups = collections.defaultdict(set)
for g, p, v in chosen: groups[p, v].add(g)
mine = sorted(groups)[part::parts]; missing = []
for p, v in mine:
    data = get(f"{CRAN}{p}_{v}.tar.gz") or get(f"{CRAN}Archive/{p}/{p}_{v}.tar.gz")
    try: unpack(data, os.path.join(trees, f"{p}_{v}"))
    except Exception as e: missing.append(f"{p}_{v}")
    time.sleep(0.3)
subprocess.run(["Rscript", "--vanilla", os.path.join(here, "reference.R"), trees, os.path.join(root, "r.tsv")], check=True)
ref = collections.defaultdict(lambda: {"F": [], "D": [], "E": []})
for l in open(os.path.join(root, "r.tsv"), encoding="utf-8", errors="replace", newline="\n"):
    b = l.rstrip("\n").split("\t")
    if len(b) > 3 and b[1] in "FDE": ref[b[0]][b[1]].append(b[2:])


def one(key):
    name = "_".join(key); folder = os.path.join(trees, name)
    if not os.path.isdir(folder): return None
    got = {k: read(b, folder) for k, b in builds.items()}
    d = {"package": name, "groups": sorted(groups[key]), "signs": signs(folder), "seconds": [round(got[k][1], 2) for k in ("old", "new")]}
    if got["old"][0] is None or got["new"][0] is None: d["stopped"] = [k for k in got if got[k][0] is None]; return d
    recs = {}
    for k in got:
        r = collections.defaultdict(list)
        for x in got[k][0]: r[x["rec"] + ":" + str(x.get("lang", x.get("graph", "")))].append(x)
        recs[k] = r
    o, n = recs["old"], recs["new"]; so, sn = o["summary:"][0], n["summary:"][0]
    d["summary"] = {c: [str(so.get(c))[:80], str(sn.get(c))[:80]] for c in sorted(set(so) | set(sn)) if so.get(c) != sn.get(c)}
    d["records"] = {c: [len(o[c]), len(n[c])] for c in sorted(set(o) | set(n)) if c != "summary:" and o[c] != n[c]}
    edges = lambda r: {(e["from"], e["to"]) for e in r["call_edge:r"]}
    d["edges lost"] = sorted(edges(o) - edges(n))[:40]; d["edges new"] = sorted(edges(n) - edges(o))[:10]
    R = ref[name]; ok = {f for f, s in R["F"] if s == "ok"}
    mine_ = collections.Counter((f["file"], f["name"]) for f in n["function:r"] if f["file"] in ok)
    theirs = collections.Counter((f, m) for f, m, _ in R["D"])
    d["R"] = {"files": len(R["F"]), "files_r": sn.get("files_r"), "broken": len(R["F"]) - len(ok), "functions": sum(theirs.values()),
              "only R": [list(x) for x in list((theirs - mine_).keys())[:15]], "only new": [list(x) for x in list((mine_ - theirs).keys())[:15]],
              "n only R": sum((theirs - mine_).values()), "n only new": sum((mine_ - theirs).values())}
    if len(ok) == len(R["F"]):
        te = {(a, b) for a, b in R["E"]}; ours = edges(n); was = edges(o); loop = lambda s: {e for e in s if e[0] != e[1]}
        te, ours, was = loop(te), loop(ours), loop(was)
        d["R"].update({"edges": len(te), "e only R": len(te - ours), "e only new": len(ours - te), "old e only R": len(te - was), "old e only old": len(was - te),
                       "e R": sorted(te - ours)[:8], "e new": sorted(ours - te)[:8]})
    return d


with cf.ThreadPoolExecutor(4) as pool, gzip.open(os.path.join(out, f"part-{part}.jsonl.gz"), "wt") as f:
    done = [d for d in pool.map(one, mine) if d]
    for d in done: f.write(json.dumps(d) + "\n")
print(len(done), "packages read; not found:", len(missing), missing[:20])
