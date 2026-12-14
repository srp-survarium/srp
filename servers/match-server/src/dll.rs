// SPDX-License-Identifier: GPL-3.0-or-later

//! Windows DLL entry: runs the match server inside the process that loads it,
//! a patched copy of the game (see docs/notes/match-server-dll.md).

use std::sync::Arc;

use session::SessionStore;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(
    _h_dll: HANDLE,
    dw_reason: u32,
    _lp_reserved: *mut std::ffi::c_void,
) -> bool {
    if dw_reason == DLL_PROCESS_ATTACH {
        std::thread::spawn(|| {
            loop {
                let store = Arc::new(SessionStore::new());
                match std::panic::catch_unwind(|| crate::run(store)) {
                    Ok(Ok(())) => log::warn!("Match server exited; restarting"),
                    Ok(Err(error)) => log::error!("Match server failed: {error}; restarting"),
                    Err(_) => log::error!("Match server panicked; restarting"),
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        });
    }
    true
}
