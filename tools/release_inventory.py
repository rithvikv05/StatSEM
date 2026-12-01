"""Check the reviewed inventory of StatSEM calculation entry points."""
import argparse
import difflib
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
BASELINE = ROOT / "docs/release-calculations.json"


def source(path):
    return (ROOT / path).read_text(encoding="utf-8")


def inventory():
    menu = source("frontend/src/components/CalculationMenu.tsx")
    families = source("frontend/src/utils/model-families.ts").split("export const familyAnalyses:")[1]
    structural = source("backend-rust/src/structural_models.rs").split("pub const ANALYSES:")[1].split("];")[0]
    registered = set(re.findall(r'"([a-z-]+)"', structural))
    menus = {}
    for name, group in (("PLS-SEM", "plsGroups"), ("CB-SEM", "cbsemGroups")):
        body = menu.split(f"const {group}:")[1].split("\n];")[0]
        menus[name] = sorted(re.findall(r"\['(\w+)',\s*'", body))
    linked = set()
    for name, ids in re.findall(r"^  '?([A-Za-z ]+)'?: \[([^\]]+)\]", families, re.M):
        menus[name] = sorted(re.findall(r"'(\w+)'", ids))
        linked.update(key.replace("_", "-") for key in menus[name])
    if registered != linked:
        raise ValueError(f"Structural menu and backend registry disagree: {registered ^ linked}")
    routes = source("backend-rust/src/server.rs")
    paths = set(re.findall(r'"(/(?:analysis|power|dataset|mga|project|model|data)/[\w/-]+)"', routes.split("#[cfg(test)]")[0]))
    # The group router is dispatched separately from the main server.
    paths.update(re.findall(r'"(/mga/[\w/-]+)"', source("backend-rust/src/mga/routes.rs")))
    paths.update("/analysis/" + key for key in registered)
    request = source("backend-rust/src/lib.rs").split("pub enum Request {")[1].split("\n}")[0]
    operations = re.findall(r"^    ([A-Z]\w*)\s*[{,(]", request, re.M)
    return {"calculate_menus": menus, "engine_request_variants": sorted(operations),
            "http_paths": sorted(paths)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="refresh after reviewing entry point changes")
    args = parser.parse_args()
    actual = json.dumps(inventory(), indent=2) + "\n"
    if args.write:
        BASELINE.write_text(actual, encoding="utf-8")
    elif actual != BASELINE.read_text(encoding="utf-8"):
        sys.exit("".join(difflib.unified_diff(BASELINE.read_text(encoding="utf-8").splitlines(True),
                                              actual.splitlines(True), "reviewed", "current")))
