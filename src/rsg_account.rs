//! The Rockstar Account Linking Reward override: two checked writes in the
//! supported title build.
//!
//! The reward is product 740672017 (`0x2c25c211`). In the supported build:
//!
//! - **The check** (RVA `0x292aa70`) compares a product's key at `+0x10` with
//!   the reward's and returns a level from the state at `+0x78`: `1` when the
//!   state is 1, `2` when it is anything else, and `0` for another product.
//!   The patch turns its `sete al` into `mov al,1`, so the reward's key
//!   always returns the active level `1`.
//! - **The query** (RVA `0x9ddd80`) refreshes that state: it calls the
//!   function at `0x292a9c0`, then stores `2 - result` at `+0x78` when it
//!   differs. The patch turns the call into `mov eax,1`, so the state is
//!   stored as `1`.
//!
//! Both the 29 bytes at the check and the 47 bytes at the query are compared
//! with the image before anything is written, so another build is refused
//! rather than broken. Nothing is written to the title's files: only the
//! mapped image changes.

use core::sync::atomic::{AtomicU8, Ordering};

use crate::notify::say;
use crate::patch::{self, Patch, PatchError};

/// The product check, in the supported build.
pub const CHECK_AT: usize = 0x292_aa70;
/// cmp [rcx+78h], 1; mov cl, 2; sete al; xor r8d, r8d; sub cl, al;
/// cmp [rdx+10h], 2c25c211h; movzx eax, cl; cmovne eax, r8d; ret.
pub const CHECK_CODE: [u8; 29] = [
    0x83, 0x79, 0x78, 0x01, 0xB1, 0x02, 0x0F, 0x94, 0xC0, 0x45, 0x31, 0xC0, 0x28, 0xC1, 0x81, 0x7A,
    0x10, 0x11, 0xC2, 0x25, 0x2C, 0x0F, 0xB6, 0xC1, 0x41, 0x0F, 0x45, 0xC0, 0xC3,
];
/// The reward's product key, 740672017.
pub const PRODUCT_KEY: u32 = 0x2c25_c211;
// The checked pattern compares exactly this key.
const _: () = assert!(
    u32::from_le_bytes([
        CHECK_CODE[17],
        CHECK_CODE[18],
        CHECK_CODE[19],
        CHECK_CODE[20]
    ]) == PRODUCT_KEY
);

/// `sete al` in [`CHECK_CODE`], the comparison's result.
pub const CHECK_ORIGINAL: [u8; 3] = [0x0F, 0x94, 0xC0];
/// `mov al, 1; nop`: the reward is always at the active level.
pub const CHECK_PATCHED: [u8; 3] = [0xB0, 0x01, 0x90];

/// The state query, in the supported build.
pub const QUERY_AT: usize = 0x09D_DD80;
/// push rsi; sub rsp, 20h; mov rsi, rcx; call 292a9c0h; movzx eax, al;
/// mov edx, 2; sub edx, eax; cmp edx, [rsi+78h]; jne 9ddda2h; add rsp, 20h;
/// pop rsi; ret; mov [rsi+78h], edx; lea r8d, [rax+rax+1]; mov edx, 2c25c211h.
pub const QUERY_CODE: [u8; 47] = [
    0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE, 0xE8, 0x33, 0xCC, 0xF4, 0x01, 0x0F, 0xB6, 0xC0,
    0xBA, 0x02, 0x00, 0x00, 0x00, 0x29, 0xC2, 0x3B, 0x56, 0x78, 0x75, 0x06, 0x48, 0x83, 0xC4, 0x20,
    0x5E, 0xC3, 0x89, 0x56, 0x78, 0x44, 0x8D, 0x44, 0x00, 0x01, 0xBA, 0x11, 0xC2, 0x25, 0x2C,
];
/// The `call 292a9c0h` in [`QUERY_CODE`].
pub const QUERY_ORIGINAL: [u8; 5] = [0xE8, 0x33, 0xCC, 0xF4, 0x01];
/// `mov eax, 1`: the call's result is always 1.
pub const QUERY_PATCHED: [u8; 5] = [0xB8, 0x01, 0x00, 0x00, 0x00];

/// Where the check's bytes sit in [`CHECK_CODE`].
pub const CHECK_OFFSET: usize = 6;
/// Where the query's call sits in [`QUERY_CODE`].
pub const QUERY_OFFSET: usize = 8;

/// 0 = not tried, 1 = installing, 2 = installed, 3 = failed.
static STATE: AtomicU8 = AtomicU8::new(0);

/// Applies both patches once for the title image at `base`. Its caller has
/// already checked that the image is the supported build.
pub fn install_once(base: usize) {
    if STATE
        .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let patches = [
        Patch {
            at: base + CHECK_AT + CHECK_OFFSET,
            expected: &CHECK_ORIGINAL,
            patched: &CHECK_PATCHED,
        },
        Patch {
            at: base + QUERY_AT + QUERY_OFFSET,
            expected: &QUERY_ORIGINAL,
            patched: &QUERY_PATCHED,
        },
    ];
    // SAFETY: the image check read these sites from the mapped image, and the
    // title has not started (mods load before it).
    match unsafe { patch::apply_all(&patches) } {
        Ok(()) => {
            STATE.store(2, Ordering::Release);
            say("RSG Account: local rewards active.");
        }
        Err(PatchError::OtherCode) => {
            STATE.store(3, Ordering::Release);
            say("RSG Account: unsupported code or mod conflict. Skipped.");
        }
        Err(PatchError::Protect | PatchError::Flush) => {
            STATE.store(3, Ordering::Release);
            say("RSG Account: cannot apply local rewards. No changes made.");
        }
        Err(PatchError::IncompleteRollback) => {
            STATE.store(3, Ordering::Release);
            say("RSG Account: incomplete rollback. Restart without this mod.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes each patch replaces are the ones the image check matches.
    #[test]
    fn the_patch_sites_are_inside_the_checked_patterns() {
        assert_eq!(
            &CHECK_CODE[CHECK_OFFSET..][..CHECK_ORIGINAL.len()],
            &CHECK_ORIGINAL
        );
        assert_eq!(
            &QUERY_CODE[QUERY_OFFSET..][..QUERY_ORIGINAL.len()],
            &QUERY_ORIGINAL
        );
    }

    /// A patch keeps the instruction's length, so nothing after it moves.
    #[test]
    fn the_patches_keep_their_length() {
        assert_eq!(CHECK_ORIGINAL.len(), CHECK_PATCHED.len());
        assert_eq!(QUERY_ORIGINAL.len(), QUERY_PATCHED.len());
    }

    /// The key the check compares is the reward's product key.
    #[test]
    fn the_reward_key_is_the_one_in_the_check() {
        assert_eq!(PRODUCT_KEY, 740_672_017);
        let key = u32::from_le_bytes(CHECK_CODE[17..21].try_into().unwrap());
        assert_eq!(key, PRODUCT_KEY);
    }

    /// Both patches are the intended instructions.
    #[test]
    fn the_patched_bytes_are_the_intended_instructions() {
        // mov al, 1; nop
        assert_eq!(CHECK_PATCHED[0], 0xB0);
        assert_eq!(CHECK_PATCHED[1], 1);
        // mov eax, 1
        assert_eq!(QUERY_PATCHED[..2], [0xB8, 1]);
    }
}
