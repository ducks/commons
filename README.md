# Commons

A Linux-based operating environment for content and collaboration.

Applications are independently built Rust services and clients. NixOS assembles
their systemd lifecycle, Linux identities, storage and D-Bus integration.
Use existing Linux facilities before introducing a Commons-specific framework.

This repository starts a focused implementation. The previous DiscourseOS
experiment remains in ../discourse-os; its features have not been migrated here.

## Development

Enter `nix-shell`, then use `make test`, `make lint` and `make install-hooks`.
