# Try Commons

For two visible machines exchanging messages with a guided script, use the
[network presentation](NETWORK-DEMO.md). This guide covers the single-VM demo.


This disposable NixOS VM boots into Openbox with the native Commons application
and a short joining guide. It includes its own HTTPS community, PostgreSQL,
demo certificate authority and keyring. No host users or services are modified.
The VM's desktop joins through the same remote protocol as another machine would.
The separate network acceptance test uses two actual client VMs.

## Build and boot

On a Linux host with Nix and KVM available to your user:

```sh
nix-shell --run 'make demo-build'
./scripts/run-demo
```

The first build can download/build the NixOS and GTK/WebKit dependencies. The
runner needs this Nix store closure; it is not a standalone ISO or VirtualBox image.
The QEMU window is the actual guest desktop. Leave the terminal running while
using it. Shut down from the guest or close QEMU when finished.

The VM allocates 4 GiB RAM and two virtual CPUs by default, with an 8-GiB virtual
disk. Its writable state lives under `~/.local/state/commons/demo` (or
`$XDG_STATE_HOME/commons/demo`). To use another location:

```sh
COMMONS_DEMO_STATE_DIR="$HOME/demo-workshop" ./scripts/run-demo
```

The image persists changes across boots. For a fresh demo, stop the VM and select
an empty state directory. Keep a single VM per state directory; do not run two
copies against the same writable disk. The state disk is sparse, so its virtual
capacity and actual host allocation differ. A host display is required for the
interactive window; the automated demo test uses an offscreen QEMU display.

## Join and explore

The demo automatically signs into the Linux `demo` account. An invitation is
already on its clipboard and saved in `~/Invitation.txt` inside the VM.

1. Click **Add community** and enter `https://commons.demo`.
2. Inspect the community and accept its displayed identity.
3. Paste the invitation secret with Ctrl+V and join.
4. Open **Workshop** in Chat, **Ideas** in Forum, or your Settings.

The fixture keyring is unlocked so **Save session in Linux keyring** works.
Rebooting preserves the community IDs, content and saved credentials. On a later
boot, choose the existing `commons.demo` connection; do not redeem a new invitation
unless you removed the old connection. A fresh invitation is generated each boot
for recovery, and unused invitations expire under the normal server policy.

The local **This computer** workspace is deliberately unbound for the demo user.
Joining creates a remote principal, not a Linux identity binding. The bundled
operator account seeds content through the local administrative path.

## Demo boundaries

This is not a production image. The test TLS private key is in the Nix store, the
fixture keyring password is `commons-demo`, and `demo` has passwordless sudo.
Do not expose this VM to a network or store real private data in it. The runner
adds no host port forwards. Do not reuse these certificates or credentials.

The demo is one machine for convenience. Real deployment uses your own trusted
HTTPS certificate and the [service](applications/collaboration/NETWORK.md) and
[desktop](applications/desktop/README.md) configuration. No certificate-check bypass
exists in the client. Federation and remote Documents are not implemented.

## Automated qualification

```sh
nix-shell --run 'make network-vm-test'
nix-shell --run 'make demo-vm-test'
```

The network fixture has one server and two independent graphical clients, each
with its own Linux account/keyring and remote participant. It exercises native
chat/forum exchange, stale settings, an uncertain send, server outages, server
and client reboot, membership loss, session revocation and expiry. Remote users
have no Unix account on the server. Slice 013's two-node fixture separately covers
cross-community isolation, invalid TLS/protocol/identity, and locked-keyring
removal recovery. The local native regression remains available.

Screenshots and the measured resource report are retained under
`result-network-test`; `result-demo-test` retains the real demo desktop screenshot.
The demo test also checks the clipboard invitation and keyring storage across reboot.
The resource report distinguishes configured VM memory/CPU from guest memory,
filesystem and database observations for this small fixture. These are test
measurements, not production sizing or capacity claims. The network fixture
allocates 9 GiB across its three VMs by default; it is separate from the 4-GiB demo.

See [RECOVERY.md](RECOVERY.md) for qualified database recovery and
[ALPHA.md](ALPHA.md) for the acceptance and live-demo runbook. Booting this QEMU demo
does not establish VirtualBox or arbitrary Linux desktop compatibility.

Observed in the 2026-12-04 three-machine run (74.73 seconds, five messages and two
participants): database size was 8,918,707 bytes. Guest memory in use, calculated
as MemTotal minus MemAvailable, was 273 MiB for the server, 483 MiB for Alice and
428 MiB for Bob. Writable root usage was about 66, 28 and 27 MiB respectively.
The shared Nix store closure is excluded from those root-disk figures; neither
these idle snapshots nor the fixture duration establishes production capacity.
