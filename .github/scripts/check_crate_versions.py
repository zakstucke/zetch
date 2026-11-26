# AUTOFILE
# Key: rust.crate-version-checker
# Generated file. Update through the repository template.
"""Check crate version bumps and workspace dependency versions.

Changed publishable crates must increase their version since the merge base.
Tracked crate files count when Cargo includes them in the package. Changes
to inherited workspace package fields and dependencies also count, except compatible
version-only dependency upgrades and changes confined to inherited dev-dependencies.
Root-only files such as Cargo.lock and CI configuration do not trigger bumps on
their own.
New, removed, and non-publishable packages are exempt. Private-registry packages
are checked too.

Workspace dependency references to publishable local crates must also use the
crate's current version verbatim, even when Cargo would accept an older version.

Arguments: BASE [HEAD]. See .github/RELEASING.md for the UV invocation.
"""

import argparse
import copy
import fnmatch
import os
import posixpath
import shutil
import subprocess
import tomllib
import tempfile
from pathlib import Path, PurePosixPath

import release_exceptions

from version_policy import compatible_upgrade, version_key


def git(*args):
    return subprocess.check_output(["git", *args]).decode()


def manifest(revision, path):
    return tomllib.loads(git("show", f"{revision}:{path}"))


def packages(revision):
    root = manifest(revision, "Cargo.toml")
    workspace = root.get("workspace", {})
    members = workspace.get("members", [])
    excluded = workspace.get("exclude", [])
    result = {}
    for path in git("ls-tree", "-r", "--name-only", "-z", revision).split("\0"):
        if PurePosixPath(path).name != "Cargo.toml":
            continue
        directory = str(PurePosixPath(path).parent)
        if directory != "." and (
            not any(fnmatch.fnmatchcase(directory, pattern) for pattern in members)
            or any(fnmatch.fnmatchcase(directory, pattern) for pattern in excluded)
        ):
            continue
        data = manifest(revision, path)
        if "package" not in data:
            continue
        effective = copy.deepcopy(data)
        for field, value in data["package"].items():
            if isinstance(value, dict) and value.get("workspace") is True:
                effective["package"][field] = workspace["package"][field]
        tables = [effective, *effective.get("target", {}).values()]
        for table in tables:
            for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
                for name, dep in table.get(kind, {}).items():
                    if isinstance(dep, dict) and dep.get("workspace") is True:
                        # Retain local overrides as well as the inherited declaration.
                        table[kind][name] = [workspace["dependencies"][name], dep]
        result[data["package"]["name"]] = (path, effective)
    return result


def packages_by_directory(current_packages):
    """Index package metadata by its workspace-relative directory."""
    return {
        str(PurePosixPath(path).parent): data["package"]
        for path, data in current_packages.values()
    }


def manifests_equal(previous, current):
    """Compare release-relevant changes while preserving crate-local overrides."""
    comparable = copy.deepcopy(current)
    tables = [(previous, comparable)]
    tables.extend((previous.get("target", {}).get(target, {}), table)
                  for target, table in comparable.get("target", {}).items())
    for old_table, new_table in tables:
        for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
            for alias, dependency in new_table.get(kind, {}).items():
                old_dependency = old_table.get(kind, {}).get(alias)
                # packages() represents inherited declarations as [workspace, local].
                if not isinstance(dependency, list) or not isinstance(old_dependency, list):
                    continue
                inherited, old_inherited = dependency[0], old_dependency[0]
                if kind == "dev-dependencies":
                    # Inherited test tooling does not require a new crate release.
                    dependency[0] = old_inherited
                    continue
                old_spec = (
                    {"version": old_inherited} if isinstance(old_inherited, str)
                    else dict(old_inherited)
                )
                new_spec = (
                    {"version": inherited} if isinstance(inherited, str)
                    else dict(inherited)
                )
                old_version = old_spec.pop("version", None)
                new_version = new_spec.pop("version", None)
                # Ignore only the version: source, features and other options still count.
                if old_spec == new_spec and compatible_upgrade(old_version, new_version):
                    dependency[0] = old_inherited
    return previous == comparable


def packaged_changes(base, head, before, after, changed):
    """Use Cargo's include/exclude rules at both commits, including deleted files."""
    # Git reports a submodule as one changed gitlink, not its packaged descendants.
    # Preserve the conservative bump rule instead of fetching submodule contents.
    submodules = {
        entry.split("\t", 1)[1]
        for revision in (base, head)
        for entry in git("ls-tree", "-r", "-z", revision).split("\0")
        if entry.startswith("160000 ")
    } & changed
    affected = set()
    candidates = []
    for name in before.keys() & after.keys():
        path, current = after[name]
        old_path, previous = before[name]
        if current["package"].get("publish") in (False, []) or not manifests_equal(previous, current):
            continue
        directories = [PurePosixPath(p).parent for p in (old_path, path)]
        if any(PurePosixPath(file).is_relative_to(directory)
               for file in changed for directory in directories):
            if any(PurePosixPath(file).is_relative_to(directory)
                   for file in submodules for directory in directories):
                affected.add(name)
            else:
                candidates.append(name)
    if not candidates:
        return affected

    # Keep uncommitted/generated files out of the inventories. Separate clones
    # preserve Git ignore rules without changing the caller's checkout or index.
    repository = git("rev-parse", "--show-toplevel").strip()
    cargo = shutil.which("cargo") or "cargo"
    if shutil.which("rustup"):
        # Use the caller's compiler, not an old snapshot's rust-toolchain.toml.
        cargo = subprocess.check_output(["rustup", "which", "cargo"], text=True).strip()
    inventories = {}
    # Inventories describe committed source, independent of developer Git settings.
    environment = {**os.environ, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}
    with tempfile.TemporaryDirectory() as directory:
        hooks = Path(directory) / "empty-hooks"
        hooks.mkdir()
        for revision, packages_at_revision in ((base, before), (head, after)):
            checkout = Path(directory) / revision
            # No global LFS filters: only pointer paths are needed. Disable any
            # hooks inherited from Git's template directory as well.
            subprocess.run(["git", "clone", "--quiet", "--shared", "--no-checkout",
                            "--config", f"core.hooksPath={hooks}",
                            repository, str(checkout)], check=True, env=environment)
            subprocess.run(["git", "-C", str(checkout), "checkout", "--quiet", "--detach",
                            revision], check=True, env=environment)
            for name in candidates:
                path, _ = packages_at_revision[name]
                try:
                    # Lockfile generation resolves dependencies, even for --list. It
                    # is outside the source-change policy and must stay offline here.
                    result = subprocess.run(
                        [cargo, "package", "--list", "--allow-dirty", "--offline",
                         "--exclude-lockfile", "--manifest-path", path], cwd=checkout,
                        check=True, capture_output=True, text=True, env=environment,
                    )
                except subprocess.CalledProcessError as error:
                    raise RuntimeError(f"Cannot list packaged files for {name} at {revision}: "
                                       f"{error.stderr}") from error
                files = set(result.stdout.splitlines())
                packaged = {str(PurePosixPath(path).parent / file) for file in files}
                # A nested Cargo.toml can change package membership without itself
                # being packaged. Compare inventories as well as changed paths.
                if changed & packaged or (name in inventories and inventories[name] != files):
                    affected.add(name)
                inventories[name] = files
    return affected


def check_workspace_versions(head, current_packages):
    dependencies = manifest(head, "Cargo.toml").get("workspace", {}).get("dependencies", {})
    local_packages = packages_by_directory(current_packages)
    failures = 0
    print("Workspace dependency versions:")
    for alias, dependency in sorted(dependencies.items()):
        if not isinstance(dependency, dict) or "path" not in dependency:
            continue
        package = local_packages.get(posixpath.normpath(dependency["path"]))
        if package is None:
            continue
        publish = package.get("publish", True)
        if publish is False or publish == []:
            continue
        expected = package["version"]
        actual = dependency.get("version")
        matches = actual == expected
        status = "OK" if matches else "ERROR"
        print(f"{status}: workspace.dependencies.{alias}: "
              f"reference {actual if actual is not None else '(missing)'}; "
              f"{package['name']} version {expected}")
        if not matches:
            failures += 1
    if failures:
        print("Update workspace dependency versions to match their crates "
              "(just sync-workspace-local-versions).")
    return failures


def exception_text(revision):
    path = release_exceptions.PATH
    # Check existence separately so a failed Git read cannot silently waive policy.
    if not git("ls-tree", "--name-only", revision, "--", path).strip():
        return ""
    return git("show", f"{revision}:{path}")


def crate_changes(base, head, before, after):
    """Classify source and effective-manifest changes for gating and release planning."""
    # Include both sides of moves between crates.
    changed = set(git("diff", "--no-renames", "--name-only", "-z", base, head).split("\0")) - {""}
    changed_packages = packaged_changes(base, head, before, after, changed)
    result = {}
    for name in before.keys() | after.keys():
        if name not in before or name not in after:
            result[name] = []
            continue
        _, previous = before[name]
        _, current = after[name]
        reasons = []
        if name in changed_packages:
            reasons.append("package contents or submodule changed")
        if not manifests_equal(previous, current):
            reasons.append("effective manifest changed")
        if reasons:
            result[name] = reasons
    return result


def check(base, head):
    base = git("merge-base", base, head).strip()
    head = git("rev-parse", head).strip()
    _, waiver = release_exceptions.parse(exception_text(head))
    if waiver and waiver['id'] == release_exceptions.previous_waiver_id(exception_text(base)):
        waiver = None
    print(f"Comparing merge base {base} -> head {head}")
    before = packages(base)
    after = packages(head)
    changes = crate_changes(base, head, before, after)
    failures = 0
    changed_count = 0
    waived_count = 0
    for name in sorted(changes):
        if name not in after:
            path, previous = before[name]
            old = previous["package"]["version"]
            print(f"EXEMPT: {name} {old} -> (removed) [{path}; removed crate]")
            changed_count += 1
            continue
        path, current = after[name]
        new = current["package"]["version"]
        if name not in before:
            print(f"EXEMPT: {name} (new) -> {new} [{path}; new crate]")
            changed_count += 1
            continue
        previous = before[name][1]
        changed_count += 1
        old = previous["package"]["version"]
        reasons = list(changes[name])
        old_key, new_key = version_key(old), version_key(new)
        if new_key > old_key:
            version_status = "version increased"
        elif new_key < old_key:
            version_status = "version decreased"
        elif old == new:
            version_status = "version unchanged"
        else:
            version_status = "SemVer precedence unchanged"
        publish = current["package"].get("publish", True)
        if publish is False or publish == []:
            status = "EXEMPT"
            reasons.append("non-publishable crate")
        elif old == new and waiver:
            status = "WAIVED"
            waived_count += 1
            reasons.append(f"version-bump-waiver {waiver['id']}: {waiver['reason']}")
        elif new_key <= old_key:
            status = "ERROR"
            failures += 1
            reasons.append(f"bump required above {old}")
        else:
            status = "OK"
        print(f"{status}: {name} {old} -> {new} ({version_status}) [{path}; {'; '.join(reasons)}]")
    if not changed_count:
        print("No changed crates.")
    workspace_failures = check_workspace_versions(head, after)
    print(f"Result: {changed_count} changed crate(s), {failures} missing version bump(s), "
          f"{waived_count} waived bump(s), {workspace_failures} workspace version mismatch(es).")
    return bool(failures or workspace_failures)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base")
    parser.add_argument("head", nargs="?", default="HEAD")
    args = parser.parse_args()
    raise SystemExit(check(args.base, args.head))
