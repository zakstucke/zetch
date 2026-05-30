#!/bin/bash

# Stop on error:
set -e

ensure_venv () {
    cd ./py_rust/

    # Make sure the venv exists:
    if [ ! -d "./.venv/" ]; then
        pipx install virtualenv || true
        virtualenv .venv/ --python=python3.12
    fi

    cd .. # this type of stuff could be fixed with hellscript

    # Activate the target venv: (runs from windows in CI too)
    if [[ "$OSTYPE" == "msys" ]]; then
        source ./py_rust/.venv/Scripts/activate
    else
        source ./py_rust/.venv/bin/activate
    fi

    # Install dev requirements:
    pip install -r ./py_rust/dev_requirements.txt

    ./dev_scripts/utils.sh py_install_if_missing ruff
}

# Has to come at the end of these files:
source ./dev_scripts/_scr_setup/setup.sh "$@"
