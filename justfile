# === AUTOBLOCK START: CONFIG ===
set unstable
set quiet
set script-interpreter := ['env', 'bash', '-e']
# === AUTOBLOCK END: CONFIG ===

# === AUTOBLOCK START: CALL_RECIPE ===
call_recipe := just_executable() + " --justfile=" + justfile()
# === AUTOBLOCK END: CALL_RECIPE ===

# === AUTOBLOCK START: DEFAULT ===
default:
  @just --list --justfile {{justfile()}} --list-heading $'Project recipes…\n'
# === AUTOBLOCK END: DEFAULT ===
# === AUTOBLOCK START: BUMP-ALL-MINOR ===

# Lazy way of updating, bump all libs minor versions:
[script]
bump-all-minor:
    for dir in $({{ call_recipe }} _workspace-member-dirs); do
        # Skip if publish = false
        if ! zetch read $dir/Cargo.toml package.publish | grep -q 'false'; then
            pkg_name=$(zetch read $dir/Cargo.toml package.name)
            current_version=$(zetch read $dir/Cargo.toml package.version)
            new_version=$(echo $current_version | awk -F. '{printf "%d.%d.%d", $1, $2, $3+1}')

            # Color codes
            CYAN='\033[0;36m'
            YELLOW='\033[1;33m'
            GREEN='\033[0;32m'
            BOLD='\033[1m'
            RESET='\033[0m'

            # Print with colors
            echo -e "${CYAN}${BOLD}$pkg_name${RESET}: ${YELLOW}$current_version${RESET} -> ${GREEN}$new_version${RESET}"
            zetch put $dir/Cargo.toml package.version "$new_version"
        fi
    done

    {{ call_recipe }} sync-workspace-local-versions

# === AUTOBLOCK END: BUMP-ALL-MINOR ===

# === AUTOBLOCK START: SYNC-WORKSPACE-LOCAL-VERSIONS ===

# Make sure the local lib versions are up to date in the workspace Cargo.toml:
[script]
sync-workspace-local-versions:
    for dir in $({{ call_recipe }} _workspace-member-dirs); do
        CRATE_NAME=$(zetch read $dir/Cargo.toml package.name)
        CRATE_VERSION=$(zetch read $dir/Cargo.toml package.version)

        if zetch read Cargo.toml workspace.dependencies.$CRATE_NAME >/dev/null 2>&1 ; then
            zetch put Cargo.toml workspace.dependencies.$CRATE_NAME.version "$CRATE_VERSION"
        fi
    done

# === AUTOBLOCK END: SYNC-WORKSPACE-LOCAL-VERSIONS ===
# === AUTOBLOCK START: PUBLISH ===

# Validate the same release policy, APIs, packages, and docs as CI without uploading.
[script]
release-check *packages:
    uv run --no-project --python 3.15.2 python .github/scripts/release.py check {{ quote(packages) }}

# === AUTOBLOCK END: PUBLISH ===
# === AUTOBLOCK START: WORKSPACE-MEMBER-DIRS ===

[script]
_workspace-member-dirs:
    zetch read ./Cargo.toml workspace.members | jq -r '.[]' | while read -r member; do
        [ -z "$member" ] && continue
        for dir in $member; do
            [ -d "$dir" ] || continue
            [ -f "$dir/Cargo.toml" ] || continue
            echo "$dir"
        done
    done

# === AUTOBLOCK END: WORKSPACE-MEMBER-DIRS ===
