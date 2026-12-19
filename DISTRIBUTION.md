# Building and validating Igneous binaries

## Build from source

Use Rust 1.85 or newer with the native linker and platform SDK. On macOS
install the Xcode Command Line Tools; on Linux install a C compiler and
linker; on Windows use the Rust MSVC toolchain and Visual Studio Build Tools
with the Desktop development with C++ workload and Windows SDK.

From the Igneous source directory:

```sh
cargo build --locked --release -p igneous -p igneous-backend
```

Cargo retrieves uncached dependencies on the first build. Once the locked
dependencies and toolchain are cached, add `--offline` to build without network
access. Run `target/release/igneous --version` and `target/release/igneous --help`
to confirm the build (use `.\target\release\igneous.exe` in PowerShell).

Put the two binaries in a directory on `PATH` or set Neovim's `cli` and
`backend` setup options to their absolute paths. Run `:checkhealth igneous`
to diagnose missing executables. Install the Neovim plugin separately with
your existing plugin manager or as a native package.

## Package validation

**Validate binary packages** runs on pushes to `phase-6-distribution`. It
pins the Rust and Python versions, builds with `Cargo.lock`, and runs both
archived executables on the corresponding host. Once the workflow exists
on the default branch, it can also be run manually for a selected ref.
The workflow does not upload executable archives.

| Runner | Target | Archive |
| --- | --- | --- |
| macOS 15, Apple silicon | `aarch64-apple-darwin` | `igneous-aarch64-apple-darwin.tar.gz` |
| Ubuntu 24.04, x86-64 (glibc) | `x86_64-unknown-linux-gnu` | `igneous-x86_64-unknown-linux-gnu.tar.gz` |
| Windows Server 2025, x86-64 (MSVC) | `x86_64-pc-windows-msvc` | `igneous-x86_64-pc-windows-msvc.zip` |

The packager produces an archive and its `.sha256` sidecar. The archive
contains `igneous`, `igneous-backend` (`.exe` on Windows),
`LICENSE`, and `THIRD-PARTY-NOTICES.txt`. The same input bytes produce the
same archive with the pinned Python/compression environment. Hosted runner
images and host linkers can change; independently compiled executable bytes
are not guaranteed to be identical.

**Binary publication is blocked pending notice review.** The notice report
copies declared license expressions and matching
top-level notice files or explicit `license-file` entries from locked, target-filtered
Cargo registry packages. It may include packages used only for build or tests.
Source-file and nested third-party notices, license obligations, and notices for
linked Rust toolchain or platform components still need review before publication.
The workflow does not publish releases or create tags.

To check a locally built archive before extracting it, place the archive and
sidecar in the same directory. On macOS or Linux, replace the sample name with
the one you downloaded:

```sh
shasum -a 256 -c igneous-aarch64-apple-darwin.tar.gz.sha256
```

On Windows, in PowerShell:

```powershell
$archive = 'igneous-x86_64-pc-windows-msvc.zip'
$expected = (Get-Content -LiteralPath "$archive.sha256" -Raw).Split(' ')[0]
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash -ne $expected) {
    throw 'Igneous archive checksum mismatch'
}
```

For local validation, run `python3 -I tests/test_packaging.py` (use `python`
on Windows). It needs Python 3.12 or newer and uses synthetic headers for all
three formats. To validate a native package locally, use the corresponding
commands from `.github/workflows/package.yml`. The packager uses the root
`LICENSE` and needs no developer documentation.
