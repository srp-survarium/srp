<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# Match server as a DLL

From the `user-state` branch: `match-server` also builds as a Windows DLL
(`servers/match-server/src/dll.rs`) that starts the match server in the process
that loads it. The `inject-server-dll` patch in `resources/patches/` turns a copy
of `survarium.exe`, `match-server-boot.exe`, into a host that loads the DLL and
sleeps, so the server runs with the game's code in its process
(`allow-multiple-instances` is its companion patch). The `match-server-boot`
crate is the same loader in Rust, the source of the patch (`cargo asm`). Start
the host with `.\match-server-boot.exe -no_splash_screen`.

```bash
# Run match-server
cargo build --lib --target=i686-pc-windows-msvc ; cargo run --bin match-server-boot --target=i686-pc-windows-msvc


# Apply patch to match-server-boot.exe (which is renamed survarium.exe)
SURVARIUM_EXE='D:\Projects\Survarium\binaries\win32\match-server-boot.exe' \
    cargo run --bin nasm-decompiler -- \
    --patch-name inject-server-dll \
    patch-survarium


cargo asm --target=i686-pc-windows-msvc --bin match-server-boot
```
