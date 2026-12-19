"""Offline packaging contracts; no Rust target toolchains are needed."""

import hashlib
import json
from pathlib import Path
import runpy
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch
import zipfile


SCRIPT = Path(__file__).resolve().parents[1] / "scripts/package_release.py"
MAC = "aarch64-apple-darwin"
LINUX = "x86_64-unknown-linux-gnu"
WINDOWS = "x86_64-pc-windows-msvc"
LICENSE = b"Fixture license text.\n"
NOTICES = "THIRD-PARTY-NOTICES.txt"


def binary_header(target):
    if target == MAC:
        # MH_MAGIC_64, CPU_TYPE_ARM64, CPU_SUBTYPE_ARM64_ALL, MH_EXECUTE.
        return struct.pack("<8I", 0xFEEDFACF, 0x0100000C, 0, 2, 0, 0, 0, 0)
    if target == LINUX:
        # ELF64, little-endian, current version, ET_DYN (PIE), EM_X86_64.
        return b"\x7fELF\x02\x01\x01" + bytes(9) + struct.pack("<HHI", 3, 62, 1) + bytes(40)
    # DOS header, PE header offset, AMD64 COFF executable, PE32+ optional header.
    return (
        b"MZ" + bytes(58) + struct.pack("<I", 64)
        + struct.pack("<4sHHIIIHHH", b"PE\0\0", 0x8664, 1, 0, 0, 0, 240, 2, 0x20B)
        + bytes(238)
    )


class PackagingTest(unittest.TestCase):
    def setUp(self):
        fixture = tempfile.TemporaryDirectory(prefix="igneous packaging ")
        self.addCleanup(fixture.cleanup)
        self.root = Path(fixture.name)
        self.script = self.root / "scripts" / SCRIPT.name
        self.script.parent.mkdir()
        if SCRIPT.exists():
            shutil.copyfile(SCRIPT, self.script)
        (self.root / "LICENSE").write_bytes(LICENSE)
        self.target_dir = self.root / "build outputs"
        registry = self.root / "registry"
        registry.mkdir()
        (registry / "Apache-LICENSE").write_bytes(b"Apache fixture\n")
        (registry / "COPYRIGHT").write_bytes(b"Copyright fixture\n")
        (registry / "terms.txt").write_bytes(b"Declared license-file fixture\n")
        (registry / "README.md").write_bytes(b"Unrelated file\n")
        self.metadata = self.root / "metadata.json"
        self.metadata.write_text(json.dumps({"packages": [{
            "name": "fixture-crate",
            "version": "1.2.3",
            "source": "registry+https://example.invalid/index",
            "manifest_path": str(registry / "Cargo.toml"),
            "license": "Apache-2.0 OR MIT",
            "license_file": "terms.txt",
        }]}), encoding="utf-8")

    def prepare(self, target):
        release_dir = self.target_dir / target / "release"
        release_dir.mkdir(parents=True)
        suffix = ".exe" if target == WINDOWS else ""
        files = {"LICENSE": LICENSE}
        for name in ("igneous", "igneous-backend"):
            filename = name + suffix
            files[filename] = binary_header(target) + name.encode("ascii")
            (release_dir / filename).write_bytes(files[filename])
        for extra in ("not part of the package", "igneous.pdb"):
            (release_dir / extra).write_text("ignored", encoding="utf-8")
        return release_dir, files

    def package(self, target, output):
        self.assertTrue(self.script.is_file(), "missing release packager")
        return subprocess.run(
            [sys.executable, self.script, target,
             "--target-dir", self.target_dir, "--output-dir", output, "--metadata", self.metadata],
            cwd=self.root, capture_output=True, text=True, timeout=30,
        )

    def test_exact_contents_checksum_and_repeatability(self):
        for target in (MAC, LINUX, WINDOWS):
            with self.subTest(target=target):
                _, files = self.prepare(target)
                first = self.root / (target + " first")
                second = self.root / (target + " second")
                for output in (first, second):
                    result = self.package(target, output)
                    self.assertEqual(result.returncode, 0, result.stderr)
                extension = ".zip" if target == WINDOWS else ".tar.gz"
                archive_name = "igneous-" + target + extension
                checksum_name = archive_name + ".sha256"
                self.assertEqual({entry.name for entry in first.iterdir()}, {archive_name, checksum_name})
                archive = first / archive_name
                checksum = hashlib.sha256(archive.read_bytes()).hexdigest()
                self.assertEqual((first / checksum_name).read_bytes(), f"{checksum}  {archive_name}\n".encode())
                self.assertEqual(archive.read_bytes(), (second / archive_name).read_bytes())
                expected_names = [*files, NOTICES]
                if target == WINDOWS:
                    with zipfile.ZipFile(archive) as package:
                        self.assertEqual(package.namelist(), expected_names)
                        for name, data in files.items():
                            self.assertEqual(package.read(name), data)
                            self.assertEqual(package.getinfo(name).date_time, (1980, 1, 1, 0, 0, 0))
                        self.check_notices(package.read(NOTICES))
                else:
                    with tarfile.open(archive) as package:
                        self.assertEqual(package.getnames(), expected_names)
                        for member in package:
                            self.assertTrue(member.isfile())
                            mode = 0o644 if member.name in ("LICENSE", NOTICES) else 0o755
                            self.assertEqual(member.mode, mode)
                            self.assertEqual((member.mtime, member.uid, member.gid), (0, 0, 0))
                            with package.extractfile(member) as stream:
                                if member.name == NOTICES:
                                    self.check_notices(stream.read())
                                else:
                                    self.assertEqual(stream.read(), files[member.name])

    def check_notices(self, notices):
        for text in (b"fixture-crate 1.2.3", b"Apache-2.0 OR MIT", b"Apache fixture\n",
                     b"Copyright fixture\n", b"Declared license-file fixture\n", b"CI validation only"):
            self.assertIn(text, notices)
        self.assertNotIn(b"Unrelated file", notices)

    def test_wrong_binary_rejected_for_each_target(self):
        for target, other in ((MAC, LINUX), (LINUX, WINDOWS), (WINDOWS, MAC)):
            with self.subTest(target=target):
                release_dir, _ = self.prepare(target)
                filename = "igneous.exe" if target == WINDOWS else "igneous"
                (release_dir / filename).write_bytes(binary_header(other))
                output = self.root / target
                result = self.package(target, output)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(f"{filename} is not a {target} executable", result.stderr)
                self.assertFalse(output.exists())

    def test_wrong_machine_and_truncated_header_rejected(self):
        release_dir, files = self.prepare(MAC)
        for header in (struct.pack("<2I", 0xFEEDFACF, 0x01000007) + files["igneous"][8:], b"\xcf"):
            (release_dir / "igneous").write_bytes(header)
            output = self.root / "out"
            result = self.package(MAC, output)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(f"igneous is not a {MAC} executable", result.stderr)
            self.assertFalse(output.exists())

    def test_missing_inputs_and_unsupported_target_leave_no_output(self):
        release_dir, _ = self.prepare(LINUX)
        output = self.root / "out"
        (release_dir / "igneous-backend").unlink()
        result = self.package(LINUX, output)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("igneous-backend", result.stderr)
        result = self.package("x86_64-apple-darwin", output)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("invalid choice", result.stderr)
        (self.root / "LICENSE").unlink()
        result = self.package(LINUX, output)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("LICENSE", result.stderr)
        self.assertFalse(output.exists())

    def test_notice_gap_is_visible_and_missing_metadata_stops_packaging(self):
        self.prepare(LINUX)
        metadata = json.loads(self.metadata.read_bytes())
        package = metadata["packages"][0]
        package["license_file"] = None
        manifest = Path(package["manifest_path"])
        for file in manifest.parent.iterdir():
            file.unlink()
        self.metadata.write_text(json.dumps(metadata), encoding="utf-8")
        output = self.root / "out"
        result = self.package(LINUX, output)
        self.assertEqual(result.returncode, 0, result.stderr)
        with tarfile.open(output / f"igneous-{LINUX}.tar.gz") as archive:
            with archive.extractfile(NOTICES) as stream:
                self.assertIn(b"No license or notice file collected", stream.read())

        self.metadata.unlink()
        output = self.root / "missing metadata"
        result = self.package(LINUX, output)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("metadata.json", result.stderr)
        self.assertFalse(output.exists())

    def test_output_directory_is_not_overwritten(self):
        self.prepare(LINUX)
        output = self.root / "existing"
        output.mkdir()
        existing = output / f"igneous-{LINUX}.tar.gz"
        existing.write_bytes(b"previous package")
        result = self.package(LINUX, output)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(list(output.iterdir()), [existing])
        self.assertEqual(existing.read_bytes(), b"previous package")

    def test_finalization_failure_leaves_no_partial_package(self):
        self.prepare(LINUX)
        output = self.root / "finalization error"
        module = runpy.run_path(str(self.script))
        link = Path.hardlink_to

        def fail_checksum(destination, source):
            if destination.suffix == ".sha256":
                raise OSError("injected finalization failure")
            link(destination, source)

        options = SimpleNamespace(
            target=LINUX, target_dir=self.target_dir, output_dir=output,
            metadata=self.metadata, smoke=False,
        )
        with patch.object(Path, "hardlink_to", fail_checksum):
            with self.assertRaisesRegex(OSError, "injected finalization failure"):
                module["package_release"](options)
        self.assertFalse(output.exists())
        result = self.package(LINUX, output)
        self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
