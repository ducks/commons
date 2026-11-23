"""Exercise the actual service and CLI on an isolated D-Bus session."""
import os
from pathlib import Path
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "target/debug"


def cli(*args, content=None, success=True):
    result = subprocess.run(
        [str(BIN / "documentsctl"), "--session", *args],
        input=content, capture_output=True, text=True, timeout=10,
    )
    assert (result.returncode == 0) == success, result.stderr
    return result.stdout


with tempfile.TemporaryDirectory() as state:
    def start():
        process = subprocess.Popen([
            str(BIN / "commons-documents"), "--session", "--state-directory", state,
        ])
        for _ in range(100):
            assert process.poll() is None, "service exited before becoming ready"
            ready = subprocess.run(
                [str(BIN / "documentsctl"), "--session", "list"],
                capture_output=True, timeout=5,
            )
            if ready.returncode == 0:
                return process
            time.sleep(0.05)
        process.terminate()
        process.wait(timeout=5)
        raise AssertionError("service failed to become ready")

    service = start()
    try:
        cli("create", "example.txt", content="Hello from Commons\n")
        assert cli("read", "example.txt") == "Hello from Commons\n"
        cli("create", "example.txt", content="replacement", success=False)
        cli("create", "../escape", content="invalid", success=False)
        cli("read", "missing", success=False)
        assert cli("list") == "example.txt\n"
        assert os.stat(Path(state) / "example.txt").st_mode & 0o777 == 0o600
        service.terminate()
        assert service.wait(timeout=5) == 0
        service = start()
        assert cli("read", "example.txt") == "Hello from Commons\n"
    finally:
        service.terminate()
        service.wait(timeout=5)
print("Documents service/CLI persistence and error checks passed")
