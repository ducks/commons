# Two-machine Commons presentation

This is a guided demo using two visible QEMU windows. Alice's Linux VM hosts a
community and a native desktop. Bob's separate Linux VM has only the native desktop.
Both join Alice over HTTPS with distinct remote principals and Linux-keyring device
sessions. The guests talk over the NixOS test driver's private virtual Ethernet
network; no host bridge, root network setup or host service installation is needed.

## Build and run

On the same Linux/Nix/KVM host used for the existing demo:

```sh
cd ~/dev/commons
nix-shell --run 'make network-demo-build'
./scripts/run-network-demo
```

Run the launcher from a terminal inside your graphical desktop. It opens two QEMU
windows. Tile them beside each other, or use QEMU's zoom controls if your screen
cannot fit both guest displays. Keep the terminal visible for the stage prompts.
The full driver is built once; the first build can download substantial NixOS,
WebKit and QEMU dependencies. Rehearse before showing it to someone.

Press Enter at each prompt to advance:

1. Boot both Linux machines. Each opens Openbox, a terminal showing its hostname
   and interfaces, and the actual packaged Commons desktop.
2. Join both clients to `https://alice` through the UI and name their profiles
   Alice and Bob. Fixture invitations are generated at runtime and passed through
   private files; the terminal does not print their bearer secrets.
3. Send a chat message from Alice, then reply from Bob. Both windows receive both.
4. Open a forum topic on Alice and reply from Bob.
5. Put Alice's systemd service into maintenance and stop it. Both clients disconnect
   and clear their private views. Bob never had a local collaboration service.
6. Start Alice's service and reconnect both clients to the same content and sessions.
7. Leave both windows open. Type your own messages, explore settings or inspect the
   guest terminals. Press Enter in the host terminal when finished to stop both VMs.

For an automatic walkthrough with short pauses between stages:

```sh
./scripts/run-network-demo --auto
```

Automatic mode still waits at the end for hands-on use. Do not interact with the
app while scripted actions are running; wait for the final prompt or pause at a
stage boundary. Ctrl+C in the launcher terminal interrupts the driver and initiates
VM cleanup. Closing an individual QEMU window midway aborts the scenario.
The driver also enforces a one-hour overall limit, including time at prompts.

## Show the Linux pieces

The guest terminals are ordinary shells. Both guests use the disposable Linux
account `demo`, with fixture password `commons-demo` and passwordless sudo. On Alice:

```sh
hostname
ip -brief address
systemctl status commons-collaboration
sudo commonsctl node-identity
```

On Bob, `systemctl status commons-collaboration` reports that the unit does not
exist. Bob still uses the community over the network. Neither desktop user is
bound to the local collaboration service; both are remote participants. Their
matching Linux UID is incidental and does not identify them to the server.

The diagram in [README.md](README.md) explains these boundaries. This is a useful
technical demo now; it is not a production deployment or a browser app.

## State, resources and evidence

Each launch creates a fresh private run directory under
`$XDG_STATE_HOME/commons/network-demos` (default `~/.local/state/commons/network-demos`).
The path is printed at startup. Screenshots cover both whole Linux desktops at
six milestones. Detailed driver output goes to `driver.log`, keeping the host
terminal readable for narration. A failure reports the log path and final lines.
Runtime sockets and disposable guest disks are isolated per run.
The launcher never reuses a previous run; remove old run directories manually when
you no longer need their artifacts. It does not remove unrelated VM state.

The two guests allocate 8 GiB RAM and four virtual CPUs total. Their writable disks
are sparse, and the Nix closure is shared with the host. This is fixture allocation,
not a minimum product requirement or a production capacity estimate. No arbitrary
Linux or VirtualBox compatibility is implied. The runner needs the host Nix store.

The fixture uses test TLS keys in the Nix store, automatic login and known passwords.
Do not expose it to other networks or put private data in it. WebKit automation is
enabled only for this demo fixture and listens on guest loopback. The driver has
administrative control over both disposable guests. The normal installed desktop
and production module do not enable this automation setting.

The exact scenario also runs unattended:

```sh
nix-shell --run 'make network-demo-test'
```

This verifies chat/forum exchange, separate remote principals, Bob's absence of a
local service, maintenance clearing and reconnect, and captures full-desktop PNGs
under `result-network-demo-test`. The guided launcher uses the same scenario with
stage prompts added. There is no video recording baked into this command; you can
record the two QEMU windows and narration using your desktop recorder.

The earlier [single-VM demo](DEMO.md), [recovery runbook](RECOVERY.md) and broader
[alpha qualification](ALPHA.md) remain available.
