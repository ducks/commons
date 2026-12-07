.PHONY: lint test release install-hooks
lint:
	git diff --check
	git diff --cached --check
	bash -n scripts/backup-collaboration scripts/restore-collaboration scripts/run-demo scripts/run-network-demo
	@for file in shell.nix nix/*.nix nix/modules/*.nix examples/nixos/*.nix; do [ ! -f "$$file" ] || nix-instantiate --parse "$$file" >/dev/null || exit; done
	@if [ -f Cargo.toml ]; then cargo fmt --all -- --check && cargo fmt --manifest-path applications/desktop/src-tauri/Cargo.toml -- --check && cargo clippy --workspace --all-targets -- -D warnings; fi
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

.PHONY: desktop-check desktop-vm-test desktop-build
desktop-check:
	nix-shell nix/desktop-shell.nix --run 'cd applications/desktop && npm ci && npm run check && npm test && npm run build && cd src-tauri && cargo fmt --check && cargo test && cargo clippy --all-targets -- -D warnings'
desktop-build:
	nix-build -E 'let pkgs = import (builtins.fetchTarball { url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz"; sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I="; }) {}; in import ./nix/desktop-package.nix { inherit pkgs; }' -o result-desktop
desktop-vm-test:
	nix-build nix/desktop-test.nix -o result-desktop-test

.PHONY: remote-identity-vm-test
remote-identity-vm-test:
	nix-build nix/remote-identity-test.nix -o result-remote-identity-test

.PHONY: gateway-vm-test openapi
openapi:
	@commons_openapi_tmp=$$(mktemp); trap 'rm -f "$$commons_openapi_tmp"' EXIT; cargo run --quiet -p commons-collaboration --bin commons-openapi > "$$commons_openapi_tmp" && chmod 644 "$$commons_openapi_tmp" && mv "$$commons_openapi_tmp" applications/collaboration/api/openapi.json
gateway-vm-test:
	nix-build nix/gateway-test.nix -o result-gateway-test

.PHONY: desktop-connections-vm-test
desktop-connections-vm-test:
	nix-build nix/desktop-connections-test.nix -o result-desktop-connections-test

.PHONY: network-vm-test
network-vm-test:
	nix-build nix/network-test.nix -o result-network-test

.PHONY: demo-build demo-vm-test
demo-build:
	nix-build nix/demo.nix -A vm -o result-demo
demo-vm-test:
	nix-build nix/demo.nix -A test -o result-demo-test

.PHONY: demo-run
demo-run: demo-build
	./scripts/run-demo

.PHONY: recovery-vm-test
recovery-vm-test:
	nix-build nix/recovery-test.nix -o result-recovery-test

.PHONY: network-demo-build network-demo-test
network-demo-build:
	nix-build nix/showcase.nix -A driverInteractive -o result-network-demo
network-demo-test:
	nix-build nix/showcase.nix -o result-network-demo-test

.PHONY: architecture-diagram share-pack
architecture-diagram:
	dot -Tpng docs/media/commons-architecture.dot -o docs/media/commons-architecture.png
	dot -Tsvg docs/media/commons-architecture.dot -o docs/media/commons-architecture.svg
share-pack:
	python3 scripts/build-share-pack.py

.PHONY: installation-vm-test installation-config-test
installation-config-test:
	nix-instantiate --eval --strict nix/installation-config-test.nix
installation-vm-test:
	nix-build nix/installation-test.nix -o result-installation-test
