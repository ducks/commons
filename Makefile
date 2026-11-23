.PHONY: lint test release install-hooks
lint:
	git diff --check
	git diff --cached --check
	@for file in shell.nix nix/*.nix nix/modules/*.nix; do [ ! -f "$$file" ] || nix-instantiate --parse "$$file" >/dev/null || exit; done
	@if [ -f Cargo.toml ]; then cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings; fi
test:
	cargo build --workspace
	cargo test --workspace
	dbus-run-session -- python3 tests/documents.py
release:
	cargo build --workspace --release
install-hooks:
	install -m 755 scripts/pre-commit "$$(git rev-parse --git-path hooks)/pre-commit"

.PHONY: vm-test
vm-test:
	nix-build nix/test.nix -o result-test

.PHONY: collaboration-vm-test
collaboration-vm-test:
	nix-build nix/collaboration-test.nix -o result-collaboration-test
