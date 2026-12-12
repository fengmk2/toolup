"""Packs a folder into a zip whose entries start with the folder's name, and checks the entries.

    python zip-folder.py <parent> <folder> <zip> [entry ...]

The zip holds <parent>/<folder> as <folder>/..., with forward slashes on every system. Each
<entry> given must be in it, or the script removes the zip and exits with 1. The Windows terminal
app ships this way: NSH writes a tar.gz, and Windows users and Scoop expect a zip.
"""

import os
import sys
import zipfile


def main(parent, folder, path, required):
    root = os.path.join(parent, folder)
    if not os.path.isdir(root):
        sys.exit(f"{root} is not a folder")
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for directory, subdirectories, files in os.walk(root):
            subdirectories.sort()
            for name in sorted(files):
                file = os.path.join(directory, name)
                entry = os.path.relpath(file, parent).replace(os.sep, "/")
                archive.write(file, entry)
    with zipfile.ZipFile(path) as archive:
        entries = archive.namelist()
    missing = [entry for entry in required if entry not in entries]
    print(f"{path}: {len(entries)} files, {os.path.getsize(path)} bytes")
    for entry in entries:
        print(f"  {entry}")
    if missing:
        os.remove(path)
        sys.exit(f"The zip lacks {', '.join(missing)}")


if __name__ == "__main__":
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:])
