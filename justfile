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

# Publish all crates where the current version is not yet published to the given registry and the given registry is the intended target. Optionally specify package names to publish only those.
[script]
publish registry *packages:
    REGISTRY="{{ registry }}"
    if [ "$REGISTRY" = "crates.io" ]; then
        REGISTRY="crates-io"
    fi

    # Check and install cargo-workspaces if missing:
    if ! command -v cargo-workspaces >/dev/null 2>&1; then
        echo "Installing cargo-workspaces..."
        cargo binstall cargo-workspaces --version 0.4.2 --locked --no-confirm
    fi

    # Check and install cargo-semver-checks if missing:
    if ! command -v cargo-semver-checks >/dev/null 2>&1; then
        echo "Installing cargo-semver-checks..."
        # https://github.com/obi1kenobi/cargo-semver-checks/pull/1286
        # cargo binstall cargo-semver-checks --no-confirm
        cargo install --git https://github.com/zakstucke/cargo-semver-checks.git --rev 41344d77f5f04ab5ffaea544e875f8ce1ef113b8 --locked cargo-semver-checks
    fi

    MEMBER_DIRS=$({{ call_recipe }} _workspace-member-dirs)
    pkg_dir() {
        for dir in $MEMBER_DIRS; do
            [ "${dir##*/}" = "$1" ] && { echo "$dir"; return; }
        done
    }

    # Identify the libraries, and find the publish order using cargo-workspaces:
    ALL_PACKAGES=($(cargo workspaces plan 2>/dev/null))

    # If specific packages were provided, filter to only those (preserving dependency order):
    if [ -n "{{ packages }}" ]; then
        FILTER=({{ packages }})
        PACKAGES=()
        for pkg in "${ALL_PACKAGES[@]}"; do
            for f in "${FILTER[@]}"; do
                if [ "$pkg" = "$f" ]; then
                    PACKAGES+=("$pkg")
                    break
                fi
            done
        done
    else
        PACKAGES=("${ALL_PACKAGES[@]}")
    fi

    {{ call_recipe }} sync-workspace-local-versions

    # It's easy to forget to bump a crate that depends on siblings that have been major version bumped, or the deps themselves have been major version bumped, this attempts to catch that early.
    catch_needs_bump() {
        pkg="$1"

        pkg_path=$(pkg_dir "$pkg")

        # This gets the current published version and dependency versions:
        search_result=$(cargo info --verbose --registry "$REGISTRY" "$pkg" 2>/dev/null) || status=$?
        status=${status:-0}
        # 101 returned when not found
        if [ $status -eq 101 ]; then
            echo "  $pkg not found with cargo info, assuming not yet published"
            return 0
        elif [ $status -ne 0 ]; then
            echo "Error: 'cargo info' failed for package '$pkg' with status $status"
            return $status
        fi

        pkg_version=$(echo "$search_result" | grep '^version:' | sed 's/version: \([^ ]*\).*/\1/')

        BUMP=false
        if [ "$pkg_version" == "$(zetch read $pkg_path/Cargo.toml package.version)" ]; then
            # Loop through the each dependency:
            while read -r line; do
                # Skip empty lines and section headers
                if [[ -z "$line" ]] || [[ "$line" =~ ^[a-z-]+: ]]; then
                    continue
                fi

                # Remove leading spaces
                dep=$(echo "$line" | sed 's/^ *//')

                # Remove the leading + if it exists
                dep="${dep#+}"

                # Split using parameter expansion
                dep_package="${dep%@*}"    # Everything before the last @
                dep_version="${dep#*@}"    # Everything after the first @

                # need to check both foo = { version = "0.1.0" } or foo = "0.1.0"
                dep_workspace_version=$(zetch read ./Cargo.toml workspace.dependencies.$dep_package.version 2>/dev/null \
                    || zetch read ./Cargo.toml workspace.dependencies.$dep_package 2>/dev/null \
                    || echo "")
                if [ -z "$dep_workspace_version" ]; then
                    continue
                fi

                dep_workspace_major_version=$(echo "$dep_workspace_version" | sed 's/^0\.//g' | cut -d'.' -f1)
                dep_live_major_version=$(echo "$dep_version" | sed 's/^0\.//g' | cut -d'.' -f1)

                if [ "$dep_workspace_major_version" != "$dep_live_major_version" ]; then
                    echo -e "\033[33mBump \033[1m$pkg\033[0m\033[33m, semver incompatible change to dependency \033[1m$dep_package\033[0m \033[31mv$dep_version\033[0m \033[33m->\033[0m \033[32mv$dep_workspace_version\033[0m\033[33m.\033[0m"
                    BUMP=true
                fi
            done < <(echo "$search_result" | awk '/^dependencies:$/,/^(build-dependencies:|dev-dependencies:|$)/' | grep '^ ')
        fi
        if [ "$BUMP" = true ]; then
            return 1
        else
            return 0
        fi
    }

    # Run in parallel as cargo search is a bit slow, and this will run for everything in the workspace:
    for pkg in "${PACKAGES[@]}"; do
        (
            catch_needs_bump "$pkg"
        ) &
        pids+=($!)
    done

    # Wait for them all to finish, and check if anything should be bumped:
    SOMETHING_NEEDS_BUMP=false
    for pid in "${pids[@]}"; do
        if ! wait "$pid"; then
            SOMETHING_NEEDS_BUMP=true
        fi
    done

    if [ "$SOMETHING_NEEDS_BUMP" = true ]; then
        read -r -p "At least 1 crate still should get a version bump. Continue publishing anyway? (y/n) " answer
        if [[ ! "$answer" =~ ^([Yy]|[Yy][Ee][Ss])$ ]]; then
            echo "Aborting."
            exit 1
        fi
    fi

    TO_PUBLISH_DIRS=()
    maybe_prepare_publish() {
        CRATE_NAME=$(zetch read $1/Cargo.toml package.name)
        CRATE_VERSION=$(zetch read $1/Cargo.toml package.version)

        PUBLISH_CONFIG=$(zetch read $1/Cargo.toml package.publish 2>/dev/null || echo false)
        if { [ "$REGISTRY" = "crates-io" ] && [ "$PUBLISH_CONFIG" = "true" ]; } \
            || echo "$PUBLISH_CONFIG" | jq -e --arg registry "$REGISTRY" \
                'type == "array" and index($registry) != null' >/dev/null; then
            ONE_FOUND=true

            # Skip if this version is already published:
            PUBLISHED_VERSION=$(cargo search --registry "$REGISTRY" "$CRATE_NAME" 2>/dev/null | head -n1 | grep "^$CRATE_NAME = " | cut -d'"' -f2)

            if [ "$CRATE_VERSION" = "$PUBLISHED_VERSION" ]; then
                echo "  Skipping: $CRATE_NAME v$CRATE_VERSION (already published)"
                return 0
            fi

            echo "  Checking: $CRATE_NAME v$CRATE_VERSION (last published: ${PUBLISHED_VERSION:-"not found"})"

            # Check if binary, lib or both:
            CONTAINS_BINARY=false
            if [ -f "$1/src/main.rs" ]; then
                CONTAINS_BINARY=true
            fi
            CONTAINS_LIB=false
            if [ -f "$1/src/lib.rs" ]; then
                CONTAINS_LIB=true
            fi
            if [ "$CONTAINS_BINARY" = false ] && [ "$CONTAINS_LIB" = false ]; then
                echo "Error: $CRATE_NAME contains neither src/lib.rs nor src/main.rs, likely path matching is wrong"
                exit 1
            fi

            # Only libraries can be semver checked:
            if [ "$CONTAINS_LIB" = true ]; then
                # Only items that have been published before can be semver-checked:
                if [ -n "$PUBLISHED_VERSION" ] && [ "$PUBLISHED_VERSION" != "not found" ]; then
                    if ! cargo semver-checks --package $CRATE_NAME --all-features; then
                        read -r -p "Semver incompatible changes detected in $CRATE_NAME. Continue publishing anyway? (y/n) " answer
                        if [[ ! "$answer" =~ ^([Yy]|[Yy][Ee][Ss])$ ]]; then
                            echo "Aborting."
                            exit 1
                        fi
                    fi
                else
                    echo "  Skipping semver check for $CRATE_NAME (not yet published)"
                fi
            fi

            # Check if "publish-prehook" is set in metadata, and run it if so:
            PREHOOK=$(zetch read $1/Cargo.toml package.metadata.publish-prehook 2>/dev/null || echo "")
            if [ -n "$PREHOOK" ]; then
                echo "  Running publish prehook for $CRATE_NAME: $PREHOOK"
                bash -c "cd $1 && $PREHOOK"
            fi

            TO_PUBLISH_DIRS+=("$1")

            # Doc build failure should prevent publish:
            cargo +nightly doc --package $CRATE_NAME --no-deps --all-features --target-dir ./target/doc/$CRATE_NAME
        else
            echo "  Skipping: $CRATE_NAME (not intended for registry '$REGISTRY')"
        fi
    }

    for pkg in "${PACKAGES[@]}"; do
        maybe_prepare_publish "$(pkg_dir "$pkg")"
    done

    # Now actually publish:
    for dir in "${TO_PUBLISH_DIRS[@]}"; do
        CRATE_NAME=$(zetch read $dir/Cargo.toml package.name)

        echo "  Publishing: $CRATE_NAME"
        cargo publish --package $CRATE_NAME --registry "$REGISTRY" --allow-dirty

        # Wait 0.5s to avoid rate limiting and be sure the registry is updated:
        sleep 0.5


    done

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
