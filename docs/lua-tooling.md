# Offline Lua checks

Provision the contributor tools before verification. Igneous has no Lua package
dependencies. The checks do not install packages, contact the network, or load
the user's Neovim configuration.

| Tool | Pin | Configuration |
| --- | --- | --- |
| StyLua | 2.3.1 | `.stylua.toml`: LuaJIT syntax, two spaces, LF, 120 columns |
| Luacheck | 1.2.0 | `.luacheckrc`: LuaJIT standard, `vim` provided by Neovim |
| LuaLS | 3.15.0 | `.luarc.json`: LuaJIT, modules under `lua/`, bundled Neovim API definitions |
| Neovim definitions | 0.10.0 | Set `IGNEOUS_NVIM_RUNTIME` to the absolute path of that release's `runtime` directory |

Use the same definitions in both CI lanes so diagnostics use the minimum
supported API. Either an extracted Neovim 0.10.0 distribution (`share/nvim/runtime`)
or the upstream 0.10.0 source tree (`runtime`) provides those definitions. The
runtime directory must contain `lua/vim/_meta/api.lua`.

From the repository root, with the tools on `PATH` and `IGNEOUS_NVIM_RUNTIME`
exported, these commands exercise all three tools on the Phase 0 probe:

```sh
stylua --config-path .stylua.toml --check --verify tests/probes/nvim.lua
luacheck --config .luacheckrc --no-default-config --no-cache tests/probes/nvim.lua
lua-language-server --check="$PWD" --configpath="$PWD/.luarc.json" \
  --checklevel=Warning --logpath="$CHECK_TEMP/logs" --metapath="$CHECK_TEMP/meta"
```

Set `CHECK_TEMP` to a writable temporary directory outside the checkout. The
LuaLS command checks the entire workspace and generates built-in Lua library
metadata under `--metapath`; placing that directory inside the workspace would
cause it to diagnose the generated metadata too. All three commands return a
nonzero exit status on problems.

## CI provisioning

Run `python .github/setup_lua.py` in GitHub Actions before offline verification.
It downloads the pinned archives into `RUNNER_TEMP`, verifies their SHA-256
hashes, and publishes tool directories through `GITHUB_PATH` and
`IGNEOUS_NVIM_RUNTIME` through `GITHUB_ENV` for subsequent steps.

For manual provisioning, keep each LuaLS archive's full layout intact and add
its `bin` directory to `PATH`. Add the directories containing `stylua` and
`luacheck` (`.exe` on Windows) to `PATH` as well, and set
`IGNEOUS_NVIM_RUNTIME` to the extracted Neovim source `runtime` directory.

| Release | ubuntu-24.04 x64 | macos-15 arm64 | windows-2025 x64 |
| --- | --- | --- | --- |
| [StyLua v2.3.1](https://github.com/JohnnyMorganz/StyLua/releases/tag/v2.3.1) | `stylua-linux-x86_64.zip` | `stylua-macos-aarch64.zip` | `stylua-windows-x86_64.zip` |
| [LuaLS 3.15.0](https://github.com/LuaLS/lua-language-server/releases/tag/3.15.0) | `lua-language-server-3.15.0-linux-x64.tar.gz` | `lua-language-server-3.15.0-darwin-arm64.tar.gz` | `lua-language-server-3.15.0-win32-x64.zip` |
| [Luacheck v1.2.0](https://github.com/lunarmodules/luacheck/releases/tag/v1.2.0) | `luacheck` | See build below | `luacheck.exe` |

Set the executable bit on StyLua after ZIP extraction on Unix, and on the
standalone Linux Luacheck binary. Preserve executable bits when extracting
LuaLS tarballs. The [Neovim source archive][nvim] is shared across all lanes;
only `neovim-0.10.0/runtime/lua` needs to be extracted for LuaLS.

### macOS Luacheck

The v1.2.0 release has no macOS binary, and its source fails to load under Lua
5.5. Build the pinned Lua 5.4.8 and LuaRocks 3.12.2 into the same private tooling
directory, then install Luacheck and its two dependencies from local rocks. This
uses the macOS runner's compiler without relying on the Homebrew formula version.

Download [Lua][lua], [LuaRocks][rocks], [argparse][argparse],
[LuaFileSystem][lfs] and [Luacheck][luacheck]; verify the hashes below. From the
tooling directory, with the Lua and LuaRocks tarballs extracted there:

```sh
tools="$PWD"
make -C lua-5.4.8 macosx install INSTALL_TOP="$tools/lua54"
(
  cd luarocks-3.12.2
  ./configure --prefix="$tools/luarocks54" --with-lua="$tools/lua54"
  make
  make install
)
for rock in argparse-0.7.1-1 luafilesystem-1.9.0-1 luacheck-1.2.0-1; do
  "$tools/luarocks54/bin/luarocks" --tree "$tools/mac-rocks54" \
    install "$tools/$rock.src.rock" --deps-mode=none || exit 1
done
"$tools/mac-rocks54/bin/luacheck" --version
```

Add `$tools/mac-rocks54/bin` to `PATH`.

### SHA-256 pins

```text
f0cfea40b3d72223497fa1650061f866e0d19a93a871aae22d3849f1bc9c2722  stylua-linux-x86_64.zip
e212e6c21e76c2b1d0f10f8dcf50ec3b5f03f02da7597e0679f539eb18ba0d53  stylua-macos-aarch64.zip
70fc56d7361c20e858bd9c3b3b643e44dc2e2007b670c816ba7fb032956e3baa  stylua-windows-x86_64.zip
4877b874c52fb7587707898da9026cc3a6c854d9bbab115ef49ac4e6a1b88007  lua-language-server-3.15.0-linux-x64.tar.gz
050f5f493f65112afc116e31281a9f73918546782d3696485dc052724838f58b  lua-language-server-3.15.0-darwin-arm64.tar.gz
76a10c05e8c947a448f00a61acead4240484cd1e2e8c66d54401c67d99b77535  lua-language-server-3.15.0-win32-x64.zip
d68da17fca0697d9e2fb04201f3884abd259fa558b3a449bccaed47f1390defc  luacheck
0f1c69c4d09f1ebb4d8df14c215e4553e2e639bd4cb7bf3c639b0daa6198317b  luacheck.exe
372ea2584b0ea2a5a765844d95206bda9e4a57eaa1a2412a9a0726bab750f828  neovim-v0.10.0-src.tar.gz
4f18ddae154e793e46eeab727c59ef1c0c0c2b744e7b94219710d76f530629ae  lua-5.4.8.tar.gz
b0e0c85205841ddd7be485f53d6125766d18a81d226588d2366931e9a1484492  luarocks-3.12.2.tar.gz
ea30d0643586a20aeb6349ca8cb7db63aefc21d9aa007c7b7168a7c564817879  argparse-0.7.1-1.src.rock
3de68d619f6ad95a27f4728814375447d921305194b7050dee6199057c31282f  luafilesystem-1.9.0-1.src.rock
4bad582d6c70cbb948fa79bc362786d8c86633fe0c26ed7383c8a134a83d3c46  luacheck-1.2.0-1.src.rock
```

[nvim]: https://codeload.github.com/neovim/neovim/tar.gz/refs/tags/v0.10.0
[lua]: https://www.lua.org/ftp/lua-5.4.8.tar.gz
[rocks]: https://luarocks.org/releases/luarocks-3.12.2.tar.gz
[argparse]: https://luarocks.org/argparse-0.7.1-1.src.rock
[lfs]: https://luarocks.org/luafilesystem-1.9.0-1.src.rock
[luacheck]: https://github.com/lunarmodules/luacheck/releases/download/v1.2.0/luacheck-1.2.0-1.src.rock
