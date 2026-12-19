"""M8.11d: apply the private routing registry to a test capture ZIP.

Usage: python3 -I scripts/m811d/exclude.py ZIP REGISTRY CAPTURE_ID OUT_ZIP

Copies ZIP to OUT_ZIP with every sample whose current route
(docs/data/registry.md: the last decision naming it for this capture id and
the ZIP's SHA-256) is `exclude` marked `"confirmed": false` in manifest.json,
so that `inkcorpus convert` drops it. Refuses a sample routed to `train`.
Reads only the manifest's sample ids and prints counts only: no formula,
prompt or ink.
"""

import hashlib
import json
import sys
import tomllib
import zipfile


def main(zip_path, registry_path, capture, out_path):
    with open(zip_path, "rb") as f:
        digest = hashlib.sha256(f.read()).hexdigest()
    with open(registry_path, "rb") as f:
        registry = tomllib.load(f)
    if registry.get("version") != 1:
        sys.exit("registry: expected version 1")
    route = {}
    for d in registry.get("decision", []):
        if d.get("capture") != capture or d.get("zip_sha256") != digest:
            continue
        for s in d["samples"]:
            if d["route"] == "clear":
                route.pop(s, None)
            else:
                route[s] = d["route"]
    if any(r == "train" for r in route.values()):
        sys.exit("a sample of this test capture is routed to training: refusing")
    excluded = {s for s, r in route.items() if r == "exclude"}
    with zipfile.ZipFile(zip_path) as src, zipfile.ZipFile(out_path, "w", zipfile.ZIP_STORED) as dst:
        manifest = json.loads(src.read("manifest.json"))
        ids = {s["id"] for s in manifest["samples"]}
        unknown = excluded - ids
        if unknown:
            sys.exit(f"{len(unknown)} excluded sample ids are not in the capture")
        for s in manifest["samples"]:
            if s["id"] in excluded:
                s["confirmed"] = False
        for info in src.infolist():
            data = src.read(info.filename)
            if info.filename == "manifest.json":
                data = json.dumps(manifest, ensure_ascii=False, indent=2).encode()
            dst.writestr(info, data)
    print(json.dumps({"zip_sha256": digest, "samples": len(ids), "routed": len(route),
                      "excluded": len(excluded)}))


if __name__ == "__main__":
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    main(*sys.argv[1:])
