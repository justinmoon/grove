default:
    @just --list

build:
    cargo build

run *args:
    cargo run -- {{args}}

test:
    cargo test

check:
    cargo clippy --all-targets
    cargo fmt --all -- --check

fmt:
    cargo fmt --all
