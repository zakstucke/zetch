#!/bin/bash

# Stop on error:
set -e

all () {
    echo "QA..."
    ./dev_scripts/test.sh qa



    echo "Python Rust..."
    ./dev_scripts/test.sh rust


    echo "Docs..."
    ./dev_scripts/test.sh docs


    echo "Done! All ok."
}

pre_till_success () {
    # Run pre-commit on all files repetitively until success, but break if not done in 5 gos
    index=0
    success=false

    # Trap interrupts and exit instead of continuing the loop
    trap "echo Exited!; exit;" SIGINT SIGTERM

    while [ $index -lt 5 ]; do
        index=$((index+1))
        echo "pre-commit attempt $index"
        if pre-commit run --all-files; then
            success=true
            break
        fi
    done

    if [ "$success" = true ]; then
        echo "pre-commit succeeded"
    else
        echo "pre-commit failed 5 times, something's wrong. Exiting"
        exit 1
    fi
}

# Runs pre-commit and all the static analysis stat_* functions:
qa () {
    pre_till_success

    echo "pyright..."
    ./dev_scripts/test.sh pyright
}


pyright () {
    ./dev_scripts/py_rust.sh install

    cd ./py_rust/
    # Activate the target venv: (runs from windows in CI too)
    if [[ "$OSTYPE" == "msys" ]]; then
        source .venv/Scripts/activate
    else
        source .venv/bin/activate
    fi
    cd ..
    python -m pyright ./py_rust

    echo pyright OK.
}


rust () {
    # Install pytest dev reqs:
    ./dev_scripts/py_rust.sh ensure_venv ./py_rust/.venv

    cd py_rust

    # Activate the target venv: (runs from windows in CI too)
    if [[ "$OSTYPE" == "msys" ]]; then
        source .venv/Scripts/activate
    else
        source .venv/bin/activate
    fi

    cargo nextest run  --all-features
    cargo build
    python -m pytest $@

    deactivate
    cd ..
}


docs () {
    DOCS_PASS=passwordpassword ./dev_scripts/docs.sh build
}


# Has to come at the end of these files:
source ./dev_scripts/_scr_setup/setup.sh "$@"
