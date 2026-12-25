Standalone native mod that unlocks the Rockstar Account Linking Reward in the supported title build.

## What's changed in v0.1.1

- Patches are now installed by a worker thread instead of inside the loader
  notification callback, which Microsoft warns against calling other modules from.
- Memory-protection restore and instruction-cache flush failures are now checked
  instead of ignored, with the original bytes put back on failure.
- A failed rollback now restores the remaining patches instead of stopping at
  the first failure.

## Install

1. Download `rsg_account.dll` below.
2. Copy it into the `mods` folder of the runner you use:
   `<runner>\mods\rsg_account.dll`
   (for example beside `vodka.exe`). Create `mods` if it does not exist.
3. Start the game as usual.

To remove it, delete the DLL from `mods`.

Works with any runner that loads mod DLLs into the game process (VODKA, LarpCity,
Kelvaroq and others); the mod changes the title's own code in memory, not the runner.

## Verify the download

Each release ships `rsg_account.dll.sha256` beside the DLL. In PowerShell (Terminal):

```powershell
$expected = (Get-Content .\rsg_account.dll.sha256).Split()[0]
(Get-FileHash .\rsg_account.dll -Algorithm SHA256).Hash.ToLower() -eq $expected
```

`True` means the file is intact. To compare by eye:

```powershell
Get-FileHash .\rsg_account.dll -Algorithm SHA256
```

In cmd.exe: `certutil -hashfile rsg_account.dll SHA256`

In Git Bash or WSL with `sha256sum`: `sha256sum -c rsg_account.dll.sha256`

The DLL is unsigned, so Windows SmartScreen may warn; the hash is the check.

## Credits

Rockstar Account Linking Reward unlock first provided by
[BingYanchi](https://github.com/BingYanchi) as a compiled DLL in
[skuza-oss/vodka#582](https://github.com/skuza-oss/vodka/pull/582#issuecomment-7854621294).

## Notes

- Only the supported original title build is patched: both patterns are checked before anything is written, and any other build is refused.
- Local rewards only: it changes what the title's own reward checks answer in memory. Nothing is written to the game files, and it does not grant account entitlements.
- Use at your own risk.
