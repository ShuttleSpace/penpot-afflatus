#!/usr/bin/env python3
"""Dependency audit: OSV vulnerability query, license record and minimal CycloneDX SBOM."""
import argparse
import hashlib
import json
import os
import subprocess
import sys
import tomllib
import urllib.request
from datetime import datetime, timezone

OSV_BATCH = "https://api.osv.dev/v1/querybatch"
DENY_LICENSE_MARKERS = ("AGPL", "SSPL", "GPL-3.0")


def parse_lock(repo):
    with open(os.path.join(repo, "Cargo.lock"), "rb") as fh:
        raw = fh.read()
    data = tomllib.loads(raw.decode())
    packages = [
        {"name": p["name"], "version": p["version"], "checksum": p.get("checksum", "")}
        for p in data.get("package", [])
    ]
    return packages, hashlib.sha256(raw).hexdigest()


def query_osv(packages):
    results_by_pkg = {}
    for start in range(0, len(packages), 400):
        chunk = packages[start : start + 400]
        payload = {
            "queries": [
                {"package": {"ecosystem": "crates.io", "name": p["name"]}, "version": p["version"]}
                for p in chunk
            ]
        }
        body = json.dumps(payload).encode()
        last_err = None
        for attempt in range(3):
            try:
                req = urllib.request.Request(
                    OSV_BATCH, data=body, headers={"Content-Type": "application/json"}
                )
                with urllib.request.urlopen(req, timeout=30) as resp:
                    decoded = json.loads(resp.read().decode())
                break
            except Exception as exc:  # retry transient network errors
                last_err = exc
        else:
            raise RuntimeError(f"OSV query failed: {last_err}")
        for p, res in zip(chunk, decoded.get("results", [])):
            vulns = res.get("vulns") or []
            results_by_pkg[f"{p['name']}@{p['version']}"] = vulns
    return results_by_pkg


def fetch_vuln(vuln_id, cache):
    if vuln_id in cache:
        return cache[vuln_id]
    req = urllib.request.Request(f"https://api.osv.dev/v1/vulns/{vuln_id}")
    last_err = None
    for attempt in range(3):
        try:
            with urllib.request.urlopen(req, timeout=30) as resp:
                data = json.loads(resp.read().decode())
            cache[vuln_id] = data
            return data
        except Exception as exc:
            last_err = exc
    raise RuntimeError(f"OSV detail query failed for {vuln_id}: {last_err}")


def severity_of(vuln):
    labels = []
    for sev in vuln.get("severity") or []:
        if sev.get("score"):
            labels.append(str(sev["score"]))
    db = vuln.get("database_specific") or {}
    if db.get("severity"):
        labels.append(str(db["severity"]).lower())
    for affected in vuln.get("affected") or []:
        for entry in affected.get("ecosystem_specific", {}).get("severity", []) if isinstance(affected.get("ecosystem_specific"), dict) else []:
            labels.append(str(entry))
        for entry in affected.get("ecosystem_specific", {}).get("affected_versions", []) if False else []:
            pass
    return labels


def licenses_from_metadata(repo):
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=repo,
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    meta = json.loads(out)
    licenses = {}
    for pkg in meta.get("packages", []):
        licenses[f"{pkg['name']}@{pkg['version']}"] = pkg.get("license") or ""
    return licenses


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", required=True)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()
    os.makedirs(args.out, exist_ok=True)
    packages, lock_sha = parse_lock(args.repo)
    licenses = licenses_from_metadata(args.repo)
    osv = query_osv(packages)
    cache = {}
    vulns = []
    high = []
    for key, entries in osv.items():
        for v in entries:
            detail = fetch_vuln(v["id"], cache)
            labels = severity_of(detail)
            row = {
                "package": key,
                "id": detail.get("id"),
                "aliases": detail.get("aliases", []),
                "summary": detail.get("summary", ""),
                "details": (detail.get("details") or "")[:500],
                "severity": labels,
                "fixed": [
                    ev.get("fixed")
                    for aff in detail.get("affected", [])
                    for rng in aff.get("ranges", [])
                    for ev in rng.get("events", [])
                    if ev.get("fixed")
                ],
            }
            vulns.append(row)
            low = " ".join(labels).lower()
            critical_terms = ("critical", "high", "cvss:3.1/av:n", "cvss:4.0/av:n")
            if any(x in low for x in ("critical",)) or "high" in low.split():
                high.append(row)
    disallowed = []
    missing_license = []
    for key, lic in sorted(licenses.items()):
        if not lic:
            missing_license.append(key)
            continue
        options = [o.strip() for o in lic.split(" OR ")]
        if all(any(marker in opt for marker in DENY_LICENSE_MARKERS) for opt in options):
            disallowed.append({"package": key, "license": lic})
    report = {
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "cargo_lock_sha256": lock_sha,
        "package_count": len(packages),
        "license_summary": {},
        "missing_license": missing_license,
        "disallowed_licenses": disallowed,
        "osv_queried_packages": len(osv),
        "vulnerabilities": vulns,
        "high_or_critical": high,
        "status": "pass" if not high and not disallowed else "fail",
    }
    counts = {}
    for key in licenses:
        if key in {f"{p['name']}@{p['version']}" for p in packages}:
            lic = licenses[key] or "UNKNOWN"
            for part in lic.split(" OR "):
                part = part.strip()
                counts[part] = counts.get(part, 0) + 1
    report["license_summary"] = dict(sorted(counts.items()))
    with open(os.path.join(args.out, "dependency-audit.json"), "w") as fh:
        json.dump(report, fh, indent=2)
    sbom = {
        "bomFormat": "CycloneDX",
        "specVersion": "1.4",
        "version": 1,
        "metadata": {"timestamp": report["generated_at"]},
        "components": [
            {
                "type": "library",
                "name": p["name"],
                "version": p["version"],
                "purl": f"pkg:cargo/{p['name']}@{p['version']}",
                "licenses": (
                    [{"license": {"name": licenses.get(f"{p['name']}@{p['version']}", "")}}]
                    if licenses.get(f"{p['name']}@{p['version']}")
                    else []
                ),
            }
            for p in packages
        ],
    }
    with open(os.path.join(args.out, "sbom.cdx.json"), "w") as fh:
        json.dump(sbom, fh, indent=2)
    print(
        f"dependency_audit packages={len(packages)} license_missing={len(missing_license)} "
        f"disallowed={len(disallowed)} vulnerabilities={len(vulns)} high_or_critical={len(high)} "
        f"lock_sha256={lock_sha}"
    )
    if report["status"] != "pass":
        sys.exit(1)


if __name__ == "__main__":
    main()
