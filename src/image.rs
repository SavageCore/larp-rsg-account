//! Finding the title image among the process's loaded modules.

use core::ffi::c_void;
use core::mem;
use core::ptr;
use core::slice;

use crate::rsg_account::{CHECK_AT, CHECK_CODE, QUERY_AT, QUERY_CODE};

type Handle = *mut c_void;

const MEM_COMMIT: u32 = 0x1000;
const PAGE_GUARD: u32 = 0x100;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> Handle;
    fn K32EnumProcessModules(
        process: Handle,
        modules: *mut Handle,
        size: u32,
        needed: *mut u32,
    ) -> i32;
    fn VirtualQuery(
        address: *const c_void,
        info: *mut MemoryBasicInformation,
        size: usize,
    ) -> usize;
}

/// `MEMORY_BASIC_INFORMATION`, as the SDK declares it for x64.
#[repr(C)]
struct MemoryBasicInformation {
    base_address: usize,
    allocation_base: usize,
    allocation_protect: u32,
    _partition: u32,
    region_size: usize,
    state: u32,
    protect: u32,
    kind: u32,
    _reserved: u32,
}

/// True when `len` bytes at `at` are committed and readable. The module list
/// holds images of any size, so a pattern is only read where it is mapped.
fn readable(at: usize, len: usize) -> bool {
    let mut info = MemoryBasicInformation {
        base_address: 0,
        allocation_base: 0,
        allocation_protect: 0,
        _partition: 0,
        region_size: 0,
        state: 0,
        protect: 0,
        kind: 0,
        _reserved: 0,
    };
    // SAFETY: a local record of the documented size.
    let written = unsafe { VirtualQuery(at as *const c_void, &mut info, mem::size_of_val(&info)) };
    if written != mem::size_of_val(&info) || info.state & MEM_COMMIT == 0 {
        return false;
    }
    let Some(end) = at.checked_add(len) else {
        return false;
    };
    let Some(region_end) = info.base_address.checked_add(info.region_size) else {
        return false;
    };
    if at < info.base_address || end > region_end || info.protect & PAGE_GUARD != 0 {
        return false;
    }
    // PAGE_READONLY, READWRITE, WRITECOPY and their execute variants.
    matches!(info.protect & 0xFF, 0x02 | 0x04 | 0x08 | 0x20 | 0x40 | 0x80)
}

/// The base of the first loaded module that is the supported title build.
pub fn matching_title_image() -> Option<usize> {
    let mut modules = [ptr::null_mut(); 1024];
    let mut needed = 0u32;
    // SAFETY: the current process's pseudo handle and a local array.
    let listed = unsafe {
        K32EnumProcessModules(
            GetCurrentProcess(),
            modules.as_mut_ptr(),
            mem::size_of_val(&modules) as u32,
            &mut needed,
        )
    };
    if listed == 0 {
        return None;
    }
    let count = (needed as usize / mem::size_of::<Handle>()).min(modules.len());
    modules[..count]
        .iter()
        .map(|&module| module as usize)
        .find(|&base| matches_title(base))
}

/// True when `base` is the supported title image: a PE whose entries at the
/// patch sites are the expected code. This is name-agnostic, so it works
/// under any loader that maps the image as a module.
pub fn matches_title(base: usize) -> bool {
    if base == 0 {
        return false;
    }
    // SAFETY: base is a module handle from the loader, so its PE image is
    // mapped and readable; the header and the size are checked before
    // anything further is read.
    unsafe {
        let Some(image_size) = size_of_image(base) else {
            return false;
        };
        let needed = (CHECK_AT + CHECK_CODE.len()).max(QUERY_AT + QUERY_CODE.len());
        if image_size < needed
            || !readable(base + CHECK_AT, CHECK_CODE.len())
            || !readable(base + QUERY_AT, QUERY_CODE.len())
        {
            return false;
        }
        let check = slice::from_raw_parts((base + CHECK_AT) as *const u8, CHECK_CODE.len());
        let query = slice::from_raw_parts((base + QUERY_AT) as *const u8, QUERY_CODE.len());
        check == &CHECK_CODE[..] && query == &QUERY_CODE[..]
    }
}

/// The mapped size (`SizeOfImage`) of the PE at `base`, if it is one.
///
/// # Safety
/// `base` is a mapped PE image (or at least readable as its header claims).
pub unsafe fn size_of_image(base: usize) -> Option<usize> {
    // SAFETY: the caller's mapped image; the header is checked first.
    unsafe {
        if base == 0 || ptr::read_unaligned(base as *const u16) != 0x5a4d {
            return None; // "MZ"
        }
        let nt = base + ptr::read_unaligned((base + 0x3c) as *const u32) as usize;
        if ptr::read_unaligned(nt as *const u32) != u32::from_le_bytes(*b"PE\0\0") {
            return None;
        }
        Some(ptr::read_unaligned((nt + 0x50) as *const u32) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Enough for both patterns with room to spare.
    const SIZE: usize = CHECK_AT + CHECK_CODE.len() + 0x1000;
    const NT_AT: usize = 0x80;

    /// A minimal mapped-PE stand-in holding the supported patterns.
    fn synthetic_image() -> Vec<u8> {
        let mut image = vec![0u8; SIZE];
        image[..2].copy_from_slice(&0x5a4du16.to_le_bytes());
        image[0x3c..0x40].copy_from_slice(&(NT_AT as u32).to_le_bytes());
        image[NT_AT..NT_AT + 4].copy_from_slice(b"PE\0\0");
        image[NT_AT + 0x50..NT_AT + 0x54].copy_from_slice(&(SIZE as u32).to_le_bytes());
        image[CHECK_AT..CHECK_AT + CHECK_CODE.len()].copy_from_slice(&CHECK_CODE);
        image[QUERY_AT..QUERY_AT + QUERY_CODE.len()].copy_from_slice(&QUERY_CODE);
        image
    }

    #[test]
    fn the_supported_patterns_are_recognized() {
        let image = synthetic_image();
        assert!(matches_title(image.as_ptr() as usize));
    }

    #[test]
    fn another_build_is_refused() {
        let mut image = synthetic_image();
        image[QUERY_AT + 8] ^= 0xFF;
        assert!(!matches_title(image.as_ptr() as usize));

        let mut image = synthetic_image();
        image[CHECK_AT] ^= 0xFF;
        assert!(!matches_title(image.as_ptr() as usize));
    }

    #[test]
    fn a_smaller_image_is_not_read_past_its_size() {
        let mut image = synthetic_image();
        image[NT_AT + 0x50..NT_AT + 0x54].copy_from_slice(&0x1000u32.to_le_bytes());
        assert!(!matches_title(image.as_ptr() as usize));
    }

    #[test]
    fn something_that_is_not_a_pe_is_refused() {
        let not_a_pe = [0u8; 0x100];
        assert!(!matches_title(not_a_pe.as_ptr() as usize));
        assert!(!matches_title(0));
    }
}
