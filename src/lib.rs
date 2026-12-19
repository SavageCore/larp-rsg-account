//! RSG Account: a standalone native mod for LARP-based runners.
//!
//! The runner loads every `.dll` in `mods` before the title starts (the
//! convention shared by VODKA, LarpCity and other forks). This DLL registers
//! for loader notifications, finds the mapped title image by checking the code
//! it patches, and makes the Rockstar Account Linking Reward report as owned.
//!
//! Nothing is written to the title's files: only the mapped image changes.

#![cfg(windows)]
// In the test build the load-time entry point is not linked, so the mod code
// it reaches has no caller.
#![cfg_attr(test, allow(dead_code))]

mod image;
mod notify;
mod patch;
mod rsg_account;

/// Runs when the runner loads this DLL from `mods`.
#[cfg(not(test))]
#[used]
#[unsafe(link_section = ".CRT$XCU")]
static INIT: unsafe extern "C" fn() = notify::init;
