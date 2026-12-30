"""Project a complete Provenance scan and the live Rule graph onto BindingCoverage."""

import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from generated.BindingCoverage import check


def read_rules(run):
    rules = {}
    page = []
    while True:
        result = json.loads(run("search", "--kind", "rule", "--include-terminal",
                                "--format", "json", "--limit", "200", *page))
        for record in result["nodes"]:
            key = record["id"]
            if key in rules:
                raise ValueError(f"Repeated Rule in search: {key}")
            rules[key] = record["status"]
        if not result["has_more"]:
            return rules
        page = ["--cursor", result["next_cursor"]]


def project(rules, report):
    sets = {
        "known": set(rules),
        "active": {key for key, status in rules.items() if status == "active"},
        "inactive": {key for key, status in rules.items() if status in {"deprecated", "archived"}},
        "implemented": set(),
        "verified": {row["rule_id"] for row in report.get("verification_bindings", [])},
        "unimplemented": set(),
        "unverified": set(),
        "inactiveBindings": set(),
        "unknownBindings": set(),
    }
    for site in report["bindings"] + report["annotations"]:
        role = "verified" if site.get("verification") is not None else "implemented"
        sets[role].add(site["rule_id"])

    # The public report identifies the kind of finding in its message.
    # Keep this reading independent of the lifecycle and evidence above.
    for finding in report["warnings"]:
        key, text = finding["rule_id"], finding["message"]
        if text == f"active rule `{key}` has no implementation":
            sets["unimplemented"].add(key)
        elif text == f"active rule `{key}` has no verification":
            sets["unverified"].add(key)
        elif text == f"unknown rule id `{key}`":
            sets["unknownBindings"].add(key)
        elif f" cites rule `{key}` with status " in text:
            sets["inactiveBindings"].add(key)
        else:
            raise ValueError(f"Unclassified finding: {text}")
    return sets


def observe(repo, binary):
    def run(*args):
        return subprocess.check_output([binary, *args, "--scope", "default", "--quiet"],
                                       cwd=repo, text=True)

    # The report includes typed verifications but omits typed implementations.
    if (repo / ".provenance/state/scopes/default/implementations/binding.jsonl").exists():
        raise ValueError("The scanner report cannot supply typed implementation bindings")
    rules = read_rules(run)
    with TemporaryDirectory() as directory:
        path = Path(directory) / "scan"
        run("check", "--bindings", "--output", str(path), "--output-format", "json")
        with path.open() as stream:
            report = json.load(stream)
    if not rules or not report["files_scanned"]:
        raise ValueError("Expected a populated graph and source scan")
    return report["commit"], project(rules, report)


def main():
    here = Path(__file__).resolve().parent
    local = here / "build/provenance"
    binary = os.environ.get("PROVENANCE", str(local) if local.exists() else "provenance")
    repo = Path(os.environ.get("PROVENANCE_REPO", here.parents[2])).resolve()
    print(subprocess.check_output([binary, "--version"], text=True).strip(), flush=True)
    commit, sets = observe(repo, binary)
    differences = check(sets)
    print(f"Scan at {commit}: {len(sets['known'])} Rules, {len(sets['active'])} active")
    for name in ("unimplemented", "unverified", "inactiveBindings", "unknownBindings"):
        print(f"  {name}: {len(sets[name])}")
    for law, kind, key in differences:
        print(f"  {law}: {kind} {key}")
    if differences:
        raise SystemExit(f"{len(differences)} differences")
    print("All four sets of findings agree with the declaration.")


if __name__ == "__main__":
    main()
