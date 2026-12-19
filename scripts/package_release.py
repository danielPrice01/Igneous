"""Package already-built Igneous executables for CI validation."""

import argparse
import gzip
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tarfile
import tempfile
import zipfile


ROOT = Path(__file__).resolve().parents[1]
MAC = "aarch64-apple-darwin"
LINUX = "x86_64-unknown-linux-gnu"
WINDOWS = "x86_64-pc-windows-msvc"
TARGETS = (MAC, LINUX, WINDOWS)
NOTICES = "THIRD-PARTY-NOTICES.txt"
NOTICE_NAME = re.compile(r"(?:^|[-_.])(licen[cs]e|copyright|notice|copying|unlicense)(?:$|[-_.])", re.I)


def matches_target(data, target):
    """Check executable format and architecture, without running the input."""
    if target == MAC:
        # 64-bit Mach-O, arm64, MH_EXECUTE.
        return (
            len(data) >= 32 and data[:8] == b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01"
            and data[12:16] == b"\x02\x00\x00\x00"
        )
    if target == LINUX:
        # Little-endian ELF64, ET_EXEC or ET_DYN (PIE), EM_X86_64.
        return (
            len(data) >= 64 and data[:7] == b"\x7fELF\x02\x01\x01"
            and data[16:18] in (b"\x02\x00", b"\x03\x00") and data[18:20] == b"\x3e\x00"
        )
    if len(data) < 64 or data[:2] != b"MZ":
        return False
    offset = struct.unpack_from("<I", data, 0x3C)[0]
    if offset < 64 or len(data) < offset + 26:
        return False
    optional_size, flags, magic = struct.unpack_from("<HHH", data, offset + 20)
    # PE signature, AMD64, executable rather than DLL, PE32+ optional header.
    return (
        data[offset:offset + 6] == b"PE\0\0\x64\x86" and flags & 0x2002 == 2
        and magic == 0x20B and 2 <= optional_size <= len(data) - offset - 24
    )


def collect_notices(metadata):
    packages = json.loads(metadata.read_bytes())["packages"]
    dependencies = sorted(
        (package for package in packages if package["source"] is not None),
        key=lambda package: (package["name"], package["version"], package["source"]),
    )
    if not dependencies:
        raise ValueError("Cargo metadata contains no registry dependencies")
    notices = BytesIO()
    notices.write(
        b"Igneous third-party notices (CI validation only)\n"
        b"Collected from locked Cargo registry packages in the target-filtered metadata.\n"
        b"This inventory may include build/test dependencies. It does not cover the Rust\n"
        b"toolchain or platform runtimes, or audit embedded notices and licensing terms.\n"
        b"Complete notice review is required before binary publication.\n"
    )
    for package in dependencies:
        if not package["source"].startswith("registry+"):
            raise ValueError(f"unsupported dependency source: {package['source']}")
        notices.write(
            f"\n=== {package['name']} {package['version']} ===\n"
            f"Declared license: {package['license'] or '(not specified)'}\n".encode("utf-8")
        )
        crate = Path(package["manifest_path"]).parent.resolve()
        files = {path for path in crate.iterdir() if path.is_file() and NOTICE_NAME.search(path.name)}
        if package["license_file"]:
            files.add(crate / package["license_file"])
        if not files:
            notices.write(b"No license or notice file collected; manual review required.\n")
        for path in sorted(files):
            name = path.resolve().relative_to(crate).as_posix()
            notices.write(f"\n--- {name} ---\n".encode("utf-8"))
            notices.write(path.read_bytes())
            notices.write(b"\n")
    return notices.getvalue()


def write_archive(archive, files, executables):
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive, "w") as package:
            for name, data in files.items():
                # ZipInfo uses 1980-01-01; use regular-file metadata consistently.
                info = zipfile.ZipInfo(name)
                info.create_system = 3
                info.external_attr = 0o100644 << 16
                package.writestr(info, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    else:
        with archive.open("wb") as stream, gzip.GzipFile(
            filename="", mode="wb", fileobj=stream, mtime=0
        ) as compressed, tarfile.open(fileobj=compressed, mode="w", format=tarfile.USTAR_FORMAT) as package:
            for name, data in files.items():
                info = tarfile.TarInfo(name)
                info.size = len(data)
                info.mode = 0o755 if name in executables else 0o644
                package.addfile(info, BytesIO(data))


def verify_archive(archive, files, extracted):
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as package:
            if package.namelist() != list(files):
                raise ValueError("unexpected ZIP contents")
            package.extractall(extracted)
    else:
        with tarfile.open(archive) as package:
            if package.getnames() != list(files):
                raise ValueError("unexpected tar contents")
            package.extractall(extracted, filter="data")
    for name, data in files.items():
        if (extracted / name).read_bytes() != data:
            raise ValueError(f"archive member differs from source: {name}")


def smoke_test(extracted, executables):
    cli, backend = (extracted / name for name in executables)
    workspace = extracted.parent / "workspace with spaces"
    workspace.mkdir()
    env = os.environ.copy()
    env.pop("IGNEOUS_CONFIG", None)
    options = dict(cwd=workspace, env=env, check=True, capture_output=True, text=True, timeout=30)
    version = subprocess.run([cli, "--version"], **options).stdout
    help_text = subprocess.run([cli, "--help"], **options).stdout
    if not version.startswith("igneous ") or "USAGE:" not in help_text.upper():
        raise ValueError("unexpected CLI version or help output")
    requests = (
        {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"versions": [1], "root": str(workspace)}},
        {"jsonrpc": "2.0", "id": 2, "method": "shutdown", "params": {}},
    )
    frames = "".join(json.dumps(request) + "\n" for request in requests)
    replies = subprocess.run([backend], input=frames, **options).stdout.splitlines()
    replies = [json.loads(reply) for reply in replies]
    if (
        len(replies) != 2 or replies[0].get("id") != 1
        or replies[0].get("result", {}).get("version") != 1
        or replies[1] != {"jsonrpc": "2.0", "id": 2, "result": None}
    ):
        raise ValueError(f"unexpected backend handshake or shutdown response: {replies}")


def package_release(args):
    output = args.output_dir.absolute()
    if output.exists() or output.is_symlink():
        raise FileExistsError(f"output directory already exists: {output}")

    suffix = ".exe" if args.target == WINDOWS else ""
    executables = ("igneous" + suffix, "igneous-backend" + suffix)
    license_text = (ROOT / "LICENSE").read_bytes()
    if not license_text.strip():
        raise ValueError("root LICENSE is empty")
    files = {"LICENSE": license_text}
    release_dir = args.target_dir / args.target / "release"
    for executable in executables:
        binary = (release_dir / executable).read_bytes()
        if not matches_target(binary, args.target):
            raise ValueError(f"{executable} is not a {args.target} executable")
        files[executable] = binary
    files[NOTICES] = collect_notices(args.metadata)

    extension = ".zip" if args.target == WINDOWS else ".tar.gz"
    with tempfile.TemporaryDirectory(prefix=".igneous-package-", dir=output.parent) as directory:
        directory = Path(directory)
        staging = directory / "artifacts"
        staging.mkdir()
        archive = staging / f"igneous-{args.target}{extension}"
        write_archive(archive, files, executables)
        with archive.open("rb") as stream:
            checksum = hashlib.file_digest(stream, "sha256").hexdigest()
        archive.with_name(archive.name + ".sha256").write_bytes(
            f"{checksum}  {archive.name}\n".encode("ascii")
        )
        extracted = directory / "extracted"
        verify_archive(archive, files, extracted)
        if args.smoke:
            smoke_test(extracted, executables)
        # Claim the destination only after the archive and optional smoke pass.
        output.mkdir(mode=0o700)
        published = []
        try:
            for artifact in sorted(staging.iterdir()):
                destination = output / artifact.name
                destination.hardlink_to(artifact)
                published.append((destination, artifact))
        except OSError:
            for destination, artifact in published:
                if destination.is_file() and destination.samefile(artifact):
                    destination.unlink()
            output.rmdir()
            raise
    print(output / archive.name)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=TARGETS)
    parser.add_argument("--target-dir", type=Path, required=True, help="Cargo target directory")
    parser.add_argument("--metadata", type=Path, required=True, help="locked Cargo metadata filtered by target")
    parser.add_argument("--output-dir", type=Path, required=True, help="new directory for the archive and checksum")
    parser.add_argument("--smoke", action="store_true", help="run the extracted executables on their native host")
    try:
        package_release(parser.parse_args())
    except (OSError, ValueError, KeyError, subprocess.SubprocessError, tarfile.TarError, zipfile.BadZipFile) as error:
        print(f"package_release: {error}", file=sys.stderr)
        if isinstance(error, subprocess.CalledProcessError) and error.stderr:
            print(error.stderr, file=sys.stderr, end="")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
