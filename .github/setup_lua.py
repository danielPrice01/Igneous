"""Provision pinned Lua verification tools on GitHub-hosted runners."""

import hashlib
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tarfile
import tempfile
from urllib.request import urlopen
import zipfile


STYLUA_RELEASE = "https://github.com/JohnnyMorganz/StyLua/releases/download/v2.3.1"
LUALS_RELEASE = "https://github.com/LuaLS/lua-language-server/releases/download/3.15.0"
LUACHECK_RELEASE = "https://github.com/lunarmodules/luacheck/releases/download/v1.2.0"

STYLUA = {
    "Linux": ("stylua-linux-x86_64.zip", "f0cfea40b3d72223497fa1650061f866e0d19a93a871aae22d3849f1bc9c2722"),
    "Darwin": ("stylua-macos-aarch64.zip", "e212e6c21e76c2b1d0f10f8dcf50ec3b5f03f02da7597e0679f539eb18ba0d53"),
    "Windows": ("stylua-windows-x86_64.zip", "70fc56d7361c20e858bd9c3b3b643e44dc2e2007b670c816ba7fb032956e3baa"),
}
LUALS = {
    "Linux": ("linux-x64.tar.gz", "4877b874c52fb7587707898da9026cc3a6c854d9bbab115ef49ac4e6a1b88007"),
    "Darwin": ("darwin-arm64.tar.gz", "050f5f493f65112afc116e31281a9f73918546782d3696485dc052724838f58b"),
    "Windows": ("win32-x64.zip", "76a10c05e8c947a448f00a61acead4240484cd1e2e8c66d54401c67d99b77535"),
}
LUACHECK = {
    "Linux": ("luacheck", "d68da17fca0697d9e2fb04201f3884abd259fa558b3a449bccaed47f1390defc"),
    "Windows": ("luacheck.exe", "0f1c69c4d09f1ebb4d8df14c215e4553e2e639bd4cb7bf3c639b0daa6198317b"),
}
RUNNER_ARCHITECTURES = {"Linux": "x86_64", "Darwin": "arm64", "Windows": "x86_64"}


def download(url, destination, expected_sha256):
    print(f"Downloading {destination.name}", flush=True)
    with urlopen(url, timeout=60) as response, destination.open("wb") as output:
        shutil.copyfileobj(response, output)

    with destination.open("rb") as downloaded:
        actual_sha256 = hashlib.file_digest(downloaded, "sha256").hexdigest()
    if actual_sha256 != expected_sha256:
        raise ValueError(
            f"SHA-256 mismatch for {destination.name}: expected {expected_sha256}, got {actual_sha256}"
        )
    return destination


def extract(archive, directory):
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as source:
            source.extractall(directory)
    else:
        with tarfile.open(archive) as source:
            source.extractall(directory, filter="data")


def make_executable(path):
    path.chmod(path.stat().st_mode | 0o111)


def build_mac_luacheck(directory):
    lua = download(
        "https://www.lua.org/ftp/lua-5.4.8.tar.gz",
        directory / "lua-5.4.8.tar.gz",
        "4f18ddae154e793e46eeab727c59ef1c0c0c2b744e7b94219710d76f530629ae",
    )
    luarocks = download(
        "https://luarocks.org/releases/luarocks-3.12.2.tar.gz",
        directory / "luarocks-3.12.2.tar.gz",
        "b0e0c85205841ddd7be485f53d6125766d18a81d226588d2366931e9a1484492",
    )
    argparse_rock = download(
        "https://luarocks.org/argparse-0.7.1-1.src.rock",
        directory / "argparse-0.7.1-1.src.rock",
        "ea30d0643586a20aeb6349ca8cb7db63aefc21d9aa007c7b7168a7c564817879",
    )
    filesystem_rock = download(
        "https://luarocks.org/luafilesystem-1.9.0-1.src.rock",
        directory / "luafilesystem-1.9.0-1.src.rock",
        "3de68d619f6ad95a27f4728814375447d921305194b7050dee6199057c31282f",
    )
    luacheck_rock = download(
        f"{LUACHECK_RELEASE}/luacheck-1.2.0-1.src.rock",
        directory / "luacheck-1.2.0-1.src.rock",
        "4bad582d6c70cbb948fa79bc362786d8c86633fe0c26ed7383c8a134a83d3c46",
    )
    extract(lua, directory)
    extract(luarocks, directory)

    lua_prefix = directory / "lua54"
    luarocks_prefix = directory / "luarocks54"
    subprocess.run(
        ["make", "-C", directory / "lua-5.4.8", "macosx", "install", f"INSTALL_TOP={lua_prefix}"],
        check=True,
    )
    luarocks_source = directory / "luarocks-3.12.2"
    subprocess.run(
        ["./configure", f"--prefix={luarocks_prefix}", f"--with-lua={lua_prefix}"],
        cwd=luarocks_source,
        check=True,
    )
    subprocess.run(["make"], cwd=luarocks_source, check=True)
    subprocess.run(["make", "install"], cwd=luarocks_source, check=True)

    tree = directory / "mac-rocks54"
    for rock in (argparse_rock, filesystem_rock, luacheck_rock):
        subprocess.run(
            [luarocks_prefix / "bin/luarocks", "--tree", tree, "install", rock, "--deps-mode=none"],
            check=True,
        )
    return tree / "bin"


def setup(directory, system):
    bin_directory = directory / "bin"
    bin_directory.mkdir()
    stylua_asset, stylua_sha = STYLUA[system]
    stylua = download(f"{STYLUA_RELEASE}/{stylua_asset}", directory / stylua_asset, stylua_sha)
    extract(stylua, bin_directory)
    if system != "Windows":
        make_executable(bin_directory / "stylua")

    luals_platform, luals_sha = LUALS[system]
    luals_asset = f"lua-language-server-3.15.0-{luals_platform}"
    luals = download(f"{LUALS_RELEASE}/{luals_asset}", directory / luals_asset, luals_sha)
    extract(luals, directory / "luals")
    paths = [bin_directory, directory / "luals/bin"]

    if system == "Darwin":
        paths.append(build_mac_luacheck(directory))
    else:
        luacheck_asset, luacheck_sha = LUACHECK[system]
        luacheck = download(f"{LUACHECK_RELEASE}/{luacheck_asset}", bin_directory / luacheck_asset, luacheck_sha)
        if system == "Linux":
            make_executable(luacheck)

    neovim = download(
        "https://codeload.github.com/neovim/neovim/tar.gz/refs/tags/v0.10.0",
        directory / "neovim-v0.10.0-src.tar.gz",
        "372ea2584b0ea2a5a765844d95206bda9e4a57eaa1a2412a9a0726bab750f828",
    )
    runtime = directory / "neovim-0.10.0/runtime"
    with tarfile.open(neovim) as source:
        members = (member for member in source if member.name.startswith("neovim-0.10.0/runtime/lua/"))
        source.extractall(directory, members=members, filter="data")
    if not (runtime / "lua/vim/_meta/api.lua").is_file():
        raise ValueError("Neovim archive is missing the API definitions")
    return paths, runtime


def main():
    system = platform.system()
    machine = platform.machine().lower().replace("amd64", "x86_64")
    if RUNNER_ARCHITECTURES.get(system) != machine:
        raise SystemExit(f"Unsupported Lua tooling runner: {system} {machine}")

    github_path = Path(os.environ["GITHUB_PATH"])
    github_env = Path(os.environ["GITHUB_ENV"])
    runner_temp = Path(os.environ["RUNNER_TEMP"]).resolve()
    directory = Path(tempfile.mkdtemp(prefix="igneous-lua-", dir=runner_temp))
    paths, runtime = setup(directory, system)

    with github_path.open("a", encoding="utf-8", newline="\n") as output:
        for path in paths:
            output.write(f"{path}\n")
    with github_env.open("a", encoding="utf-8", newline="\n") as output:
        output.write(f"IGNEOUS_NVIM_RUNTIME={runtime.as_posix()}\n")


if __name__ == "__main__":
    main()
