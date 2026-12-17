import functools
import io
import json
import os
import re
import subprocess
import sys
import tarfile
import urllib.parse
import urllib.request

REPO = os.environ.get("GITHUB_REPOSITORY", "lemonxah/zestbay")
AGENT = f"zestbay-package-badges (+https://github.com/{REPO})"
LAUNCHPAD = "https://api.launchpad.net/1.0/~lemonxah/+archive/ubuntu/tools"
COPR = "https://copr.fedorainfracloud.org/api_3/package/"
ARCH = "https://archlinux.org/packages/search/json/?name=zestbay"
CACHYOS = "https://packages.cachyos.org/package/extra/x86_64/zestbay"
MANJARO = "https://repo.manjaro.org/repo/{}/extra/x86_64/extra.db"
ZSTD = b"\x28\xb5\x2f\xfd"

CURRENT = "96dc2e"
BEHIND = "e05d44"
UNKNOWN = "9f9f9f"
RUNNING = "dfb317"

PACKAGES = {"appimage.yml": "AppImage", "deb.yml": "deb", "rpm.yml": "rpm"}
ARTIFACTS = {"AppImage": ".AppImage", "deb": ".deb", "rpm": ".rpm"}
TEST_STEPS = {"Rust tests", "Graph interaction tests", "Malformed MIDI regression tests"}


def fetch(url, token=None):
    headers = {"User-Agent": AGENT, "Accept": "application/json"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    request = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


def numbers(version):
    match = re.match(r"v?(\d+(?:\.\d+)*)", version or "")
    return tuple(int(n) for n in match.group(1).split(".")) if match else None


def clean(version):
    match = re.match(r"v?(\d+(?:\.\d+)*)", version or "")
    return match.group(1) if match else (version or "")


def github(path):
    return fetch(f"https://api.github.com/repos/{REPO}/{path}", os.environ.get("GITHUB_TOKEN"))


def release_run(workflow, tag):
    query = urllib.parse.urlencode({"branch": tag, "per_page": 1})
    runs = github(f"actions/workflows/{workflow}/runs?{query}").get("workflow_runs", [])
    return runs[0] if runs else None


def run_state(run):
    if run is None:
        return "missing"
    if run.get("status") != "completed":
        return "running"
    return "passing" if run.get("conclusion") == "success" else "failing"


def status(label, message, color):
    return {"schemaVersion": 1, "label": label, "message": message, "color": color}


def build_badge(tag):
    states = {name: run_state(release_run(workflow, tag)) for workflow, name in PACKAGES.items()}
    failing = [name for name, state in states.items() if state == "failing"]
    if failing:
        return status("build", "failing: " + ", ".join(failing), BEHIND)
    if "running" in states.values():
        return status("build", "running", RUNNING)
    if "missing" in states.values():
        return status("build", "not run", UNKNOWN)
    return status("build", "passing", CURRENT)


def tests_badge(tag):
    run = release_run("check.yml", tag)
    state = run_state(run)
    if state == "missing":
        return status("tests", "not run", UNKNOWN)
    if state == "running":
        return status("tests", "running", RUNNING)
    steps = [
        step
        for job in github(f"actions/runs/{run['id']}/jobs").get("jobs", [])
        for step in job.get("steps", [])
        if step.get("name") in TEST_STEPS
    ]
    if steps and all(step.get("conclusion") == "success" for step in steps):
        return status("tests", "passing", CURRENT)
    return status("tests", "failing", BEHIND)


def artifacts_badge(release):
    names = [a.get("name", "") for a in release.get("assets", [])]
    have = [kind for kind, ext in ARTIFACTS.items() if any(n.endswith(ext) for n in names)]
    missing = [kind for kind in ARTIFACTS if kind not in have]
    if missing:
        return status("release artifacts", "missing " + ", ".join(missing), BEHIND)
    return status("release artifacts", " | ".join(have), CURRENT)


def ppa(series):
    query = urllib.parse.urlencode(
        {
            "ws.op": "getPublishedSources",
            "source_name": "zestbay",
            "exact_match": "true",
            "status": "Published",
            "distro_series": f"https://api.launchpad.net/1.0/ubuntu/{series}",
        }
    )
    entries = fetch(f"{LAUNCHPAD}?{query}").get("entries", [])
    versions = [e["source_package_version"] for e in entries]
    return max(versions, key=lambda v: numbers(v) or (), default=None)


@functools.cache
def arch():
    rows = [r for r in fetch(ARCH).get("results", []) if r.get("pkgname") == "zestbay"]
    return max((r["pkgver"] for r in rows), key=lambda v: numbers(v) or (), default=None)


def download(url):
    request = urllib.request.Request(url, headers={"User-Agent": AGENT})
    with urllib.request.urlopen(request, timeout=120) as response:
        return response.read()


def desc(text):
    fields = {}
    for block in text.split("\n\n"):
        lines = block.strip().split("\n")
        if lines[0].startswith("%"):
            fields[lines[0]] = lines[1:]
    return fields


def pacman_db(url):
    data = download(url)
    if data.startswith(ZSTD):
        data = subprocess.run(["zstd", "-dcq"], input=data, capture_output=True, check=True).stdout
    versions = []
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:*") as db:
        for member in db:
            if not (member.isfile() and member.name.startswith("zestbay-") and member.name.endswith("/desc")):
                continue
            fields = desc(db.extractfile(member).read().decode())
            if fields.get("%NAME%") == ["zestbay"] and fields.get("%VERSION%"):
                versions.append(fields["%VERSION%"][0].split(":", 1)[-1])
    return max(versions, key=lambda v: numbers(v) or (), default=None)


def cachyos():
    page = download(CACHYOS).decode()
    found = re.findall(r'pkg_name:"zestbay"[^}]*?pkg_version:"([^"]+)"', page) or re.findall(r'pkg_version:"([^"]+)"', page)
    versions = [v.split(":", 1)[-1] for v in found]
    return max(versions, key=lambda v: numbers(v) or (), default=None)


def audinux():
    query = urllib.parse.urlencode(
        {
            "ownername": "ycollet",
            "projectname": "audinux",
            "packagename": "zestbay",
            "with_latest_succeeded_build": "true",
        }
    )
    build = fetch(f"{COPR}?{query}").get("builds", {}).get("latest_succeeded") or {}
    return (build.get("source_package") or {}).get("version")


def badge(version, latest):
    have, want = numbers(version), numbers(latest)
    if have is None:
        return {"schemaVersion": 1, "label": "", "message": "unknown", "color": UNKNOWN}
    color = CURRENT if want is None or have >= want else BEHIND
    return {"schemaVersion": 1, "label": "", "message": clean(version), "color": color}


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "badges"
    os.makedirs(out, exist_ok=True)
    release = github("releases/latest")
    latest = release["tag_name"]
    checks = {
        "build": lambda: build_badge(latest),
        "tests": lambda: tests_badge(latest),
        "artifacts": lambda: artifacts_badge(release),
    }
    for name, get in checks.items():
        try:
            result = get()
        except Exception as e:
            print(f"{name}: {e}", file=sys.stderr)
            result = status(name, "unknown", UNKNOWN)
        with open(os.path.join(out, f"{name}.json"), "w") as f:
            json.dump(result, f)
            f.write("\n")
        print(f"{name}: {result['message']}")
    sources = {
        "release": lambda: latest,
        "ubuntu-24.04": lambda: ppa("noble"),
        "ubuntu-26.04": lambda: ppa("resolute"),
        "arch": arch,
        "cachyos": cachyos,
        "endeavouros": arch,
        "manjaro-stable": lambda: pacman_db(MANJARO.format("stable")),
        "manjaro-unstable": lambda: pacman_db(MANJARO.format("unstable")),
        "fedora-audinux": audinux,
    }
    for name, get in sources.items():
        try:
            version = get()
        except Exception as e:
            print(f"{name}: {e}", file=sys.stderr)
            version = None
        result = badge(version, latest)
        with open(os.path.join(out, f"{name}.json"), "w") as f:
            json.dump(result, f)
            f.write("\n")
        print(f"{name}: {result['message']} ({'current' if result['color'] == CURRENT else 'behind' if result['color'] == BEHIND else 'unknown'})")


if __name__ == "__main__":
    main()
