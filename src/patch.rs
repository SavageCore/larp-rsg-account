//! The checked writes this mod makes to the mapped title image.
//!
//! Every site is compared with the image before anything is written, and the
//! writes already made are restored if a later one fails. There is no
//! instruction decoder: the caller names the exact bytes of the one supported
//! build.

use core::ffi::c_void;
use core::ptr;
use core::slice;

const PAGE_EXECUTE_READWRITE: u32 = 0x40;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn VirtualProtect(
        address: *const c_void,
        size: usize,
        new_protect: u32,
        old_protect: *mut u32,
    ) -> i32;
    fn FlushInstructionCache(process: *mut c_void, address: *const c_void, size: usize) -> i32;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchError {
    /// The image does not hold the expected bytes.
    OtherCode,
    /// A site could not be made writable.
    Protect,
    /// The instruction cache could not be flushed after writing.
    Flush,
    /// A write failed and restoring an earlier one failed too.
    IncompleteRollback,
}

/// One write: `expected` must be at `at` before it becomes `patched`.
pub struct Patch<'a> {
    pub at: usize,
    pub expected: &'a [u8],
    pub patched: &'a [u8],
}

/// Checks every patch against the image, then writes them all. A failure
/// while writing restores the writes already made; if that fails too, the
/// image is left partly patched and [`PatchError::IncompleteRollback`] is
/// returned.
///
/// # Safety
/// Each `at..at + expected.len()` is mapped memory of the title image that no
/// thread runs or reads yet, and each patch's two byte strings are equally
/// long.
pub unsafe fn apply_all(patches: &[Patch]) -> Result<(), PatchError> {
    for patch in patches {
        // SAFETY: the caller's mapped range.
        let found = unsafe { slice::from_raw_parts(patch.at as *const u8, patch.expected.len()) };
        if found != patch.expected {
            return Err(PatchError::OtherCode);
        }
    }
    for (index, patch) in patches.iter().enumerate() {
        // SAFETY: checked above, and the caller's promise.
        if let Err(error) = unsafe { write(patch.at, patch.patched, patch.expected) } {
            // Restore every earlier write, even if one restore fails:
            // the remaining ones can still be put back.
            let mut incomplete = false;
            for done in patches[..index].iter().rev() {
                // SAFETY: this write was just made, so the range holds
                // `patched`; restoring is the same kind of write.
                if unsafe { write(done.at, done.expected, done.patched) }.is_err() {
                    incomplete = true;
                }
            }
            return Err(if incomplete || error == PatchError::IncompleteRollback {
                PatchError::IncompleteRollback
            } else {
                error
            });
        }
    }
    Ok(())
}

/// Writes `bytes` at `at`, restoring the old page protection afterwards
/// and checking both that and the instruction-cache flush. If a step
/// after the copy fails, `undo` (the bytes being replaced) is put back
/// before the error is returned, so an `Err` other than
/// `IncompleteRollback` means the range holds what it held before.
///
/// # Safety
/// `at..at + bytes.len()` is mapped memory the caller may write, and no
/// thread is using it for the duration of the write; `undo` has the same
/// length as `bytes`.
unsafe fn write(at: usize, bytes: &[u8], undo: &[u8]) -> Result<(), PatchError> {
    match unsafe { write_checked(at, bytes) } {
        Ok(()) => Ok(()),
        Err((error, false)) => Err(error),
        Err((error, true)) => match unsafe { write_checked(at, undo) } {
            Ok(()) => Err(error),
            Err(_) => Err(PatchError::IncompleteRollback),
        },
    }
}

/// One checked protect-copy-restore-flush pass. The bool in the error
/// reports whether the copy already happened when the failure hit.
///
/// # Safety
/// `at..at + bytes.len()` is mapped memory the caller may write, and no
/// thread is using it for the duration of the write.
unsafe fn write_checked(at: usize, bytes: &[u8]) -> Result<(), (PatchError, bool)> {
    let mut old = 0u32;
    // SAFETY: the caller's range.
    if unsafe {
        VirtualProtect(
            at as *const c_void,
            bytes.len(),
            PAGE_EXECUTE_READWRITE,
            &mut old,
        )
    } == 0
    {
        return Err((PatchError::Protect, false));
    }
    // SAFETY: writable now, by the caller's promise.
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
        let mut current = 0u32;
        if VirtualProtect(at as *const c_void, bytes.len(), old, &mut current) == 0 {
            return Err((PatchError::Protect, true));
        }
        if FlushInstructionCache(GetCurrentProcess(), at as *const c_void, bytes.len()) == 0 {
            return Err((PatchError::Flush, true));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_patches_are_written() {
        let mut image = [0xAAu8; 16];
        let at = image.as_mut_ptr() as usize;
        let patches = [
            Patch {
                at,
                expected: &[0xAA; 4],
                patched: &[0x11; 4],
            },
            Patch {
                at: at + 8,
                expected: &[0xAA; 3],
                patched: &[0x22; 3],
            },
        ];
        // SAFETY: a local array no other thread uses.
        unsafe { apply_all(&patches) }.unwrap();
        assert_eq!(image[..4], [0x11; 4]);
        assert_eq!(image[4..8], [0xAA; 4]);
        assert_eq!(image[8..11], [0x22; 3]);
        assert_eq!(image[11..], [0xAA; 5]);
    }

    #[test]
    fn a_mismatch_writes_nothing() {
        let mut image = [0xAAu8; 16];
        let at = image.as_mut_ptr() as usize;
        let patches = [
            Patch {
                at,
                expected: &[0xAA; 4],
                patched: &[0x11; 4],
            },
            // The second site does not hold these bytes.
            Patch {
                at: at + 8,
                expected: &[0xBB; 3],
                patched: &[0x22; 3],
            },
        ];
        // SAFETY: a local array no other thread uses.
        assert_eq!(unsafe { apply_all(&patches) }, Err(PatchError::OtherCode));
        assert_eq!(image, [0xAA; 16], "the first site is left alone");
    }
}
