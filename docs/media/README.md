# Commons demo images

These are actual full-desktop captures from the guided two-machine NixOS test,
with synthetic conversations. Alice hosts the community service and PostgreSQL;
Bob runs only the desktop client. Both participate through HTTPS device sessions.

Captured December 6, 2026, from the slice 015 acceptance run, merged as `96f274f`.
They document that tested version; rebuilding the share pack does not rerun the VMs.

## Architecture

[PNG](commons-architecture.png) and [SVG](commons-architecture.svg) are rendered
from [Graphviz source](commons-architecture.dot). The README uses the same image.
This shows collaboration; the separate local Documents service is not pictured.

## Chat across two machines

Alice (`192.168.1.1`) hosts the community and participates from her desktop:

![Alice's community desktop with messages from both participants](alice-chat.png)

Bob (`192.168.1.2`) connects from a separate Linux VM:

![Bob's desktop showing the same conversation over HTTPS](bob-chat.png)

## Forum

![Alice's forum view after exchanging replies with Bob](forum.png)

## Service outage and recovery

Stopping Alice's systemd service disconnects Bob and clears the private view:

![Bob's desktop while the community service is stopped](service-offline.png)

Restarting the service allows reconnection to the existing community:

![Bob's desktop after reconnecting](reconnected.png)

The terminals show `hostname`, `ip -brief address`, explanatory text, and a shell
prompt. They identify the machines; they are not live service dashboards. The
`systemctl status` line is a command suggestion, not captured status output.

## Rebuild and share

From the repository root:

```sh
nix-shell nix/media-shell.nix --run 'make architecture-diagram'
nix-shell --run 'make share-pack'
```

The first command refreshes the tracked PNG and SVG. The second packages the
tracked diagram, source, this guide, and five screenshots into
`result-share-pack.zip`. It does not require a VM or change the screenshots.

To refresh screenshots, run `nix-shell --run 'make network-demo-test'`, inspect
the captures, and copy these files from `result-network-demo-test/`:

| Test output | Tracked image in this directory |
|---|---|
| `03-network-chat-alice.png` | `alice-chat.png` |
| `03-network-chat-bob.png` | `bob-chat.png` |
| `04-network-forum-alice.png` | `forum.png` |
| `05-service-offline-bob.png` | `service-offline.png` |
| `06-reconnected-bob.png` | `reconnected.png` |

Update the capture date and evidence reference above when replacing the images.
For a live presentation, follow the repository's `NETWORK-DEMO.md` or its
[online copy](https://github.com/ducks/commons/blob/main/NETWORK-DEMO.md).
