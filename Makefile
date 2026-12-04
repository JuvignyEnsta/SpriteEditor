# Raccourcis de développement (voir README).
.PHONY: all build test check fmt clippy doc manuals matrix run clean-manuals verify

all: check

build:
	cargo build --workspace --release

test:
	cargo test --workspace

fmt:
	cargo fmt --all

clippy:
	cargo clippy --workspace --all-targets -- -D warnings

doc:
	cargo doc --workspace --no-deps

check:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test --workspace

matrix:
	mkdir -p docs/user-manual/generated
	cargo run -q -p sprite-cli -- --lang fr matrix --format markdown --output docs/hardware/support-matrix.md
	cargo run -q -p sprite-cli -- --lang fr matrix --format latex --output docs/user-manual/generated/support-table.tex

manuals:
	scripts/build-manuals.sh

clean-manuals:
	scripts/build-manuals.sh --clean

run:
	cargo run --release -p sprite-app

# Vérification des exports dans les émulateurs (session graphique requise).
verify:
	cargo run -q -p sprite-verify -- all
