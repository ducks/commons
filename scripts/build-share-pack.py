"""Package the reviewed demo assets without rerunning or modifying them."""

from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

root = Path(__file__).resolve().parent.parent
names = (
    "README.md",
    "commons-architecture.dot",
    "commons-architecture.png",
    "commons-architecture.svg",
    "alice-chat.png",
    "bob-chat.png",
    "forum.png",
    "service-offline.png",
    "reconnected.png",
)
sources = [(root / "docs/media" / name, name) for name in names]
for source, _ in sources:
    if not source.is_file():
        raise FileNotFoundError(source)

output = root / "result-share-pack.zip"
with ZipFile(output, "w", compression=ZIP_DEFLATED) as archive:
    for source, name in sources:
        archive.write(source, name)
print(output)
