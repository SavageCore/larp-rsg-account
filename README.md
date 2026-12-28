# RSG Account

A standalone native mod for the title that makes the **Rockstar Account Linking Reward**
report as owned. It is a DLL and works on the title's own code in memory, so it does not
depend on the runner that launched the game: VODKA, LarpCity,
[Kelvaroq](https://github.com/fablinoo/kelvaroq) and other runners all work, as does any
loader that puts the DLL in the game process.

The reward is product `740672017` (`0x2C25C211`). It is the one the title asks about
separately from GTA+ (`620478391`), the Ultimate Edition (`1776335071`) and the pre-order
bonuses (`609351462`).

This is the standalone form of the reward DLL posted in
[skuza-oss/vodka#582](https://github.com/skuza-oss/vodka/pull/582#issuecomment-7854621294),
reimplemented from source checks rather than shipping the compiled DLL.

## Install

1. Download `rsg_account.dll` from the
   [latest release](https://github.com/SavageCore/larp-rsg-account/releases/latest).
2. Copy it into the `mods` folder next to the runner executable
   (`<runner>\mods\rsg_account.dll`, for example beside `vodka.exe`). Create `mods`
   if it does not exist.
3. Start the game through the runner as usual.

To remove it, delete the DLL from `mods`.

## My other mods

- [Exit Game](https://github.com/SavageCore/larp-exit-game): shows the pause menu's Exit
  Game item and makes it quit the title to the desktop.
- [GTA+ Unlock](https://github.com/SavageCore/larp-gta-plus-unlock): makes the title's
  local GTA+ membership checks report an active membership.
- [Quicksave](https://github.com/SavageCore/larp-quicksave): F5 quick save and F6 quick
  load for the title without opening the pause menu.
- [Date Format](https://github.com/SavageCore/larp-date-format): adds Date Format and
  Year Format rows below Clock Format and shows save dates with the full year.

## Verify the download

Each release ships `rsg_account.dll.sha256` beside the DLL:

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

## How it works

- On load, the mod registers for loader DLL notifications (`LdrRegisterDllNotification`).
- For each loaded module it checks the PE header's `SizeOfImage` and two byte patterns
  at fixed RVAs. The check is name-agnostic: any loader that maps the supported image as
  a module is recognized.
- On a match it makes two checked writes to the mapped image:
  - at RVA `0x292AA76`, `sete al` becomes `mov al,1; nop`, so the reward check always
    returns the active level for product `0x2C25C211`;
  - at RVA `0x9DDD88`, the call in the reward query becomes `mov eax,1`, so the tracked
    state is stored as active.

  Every byte is compared before anything is written. If a write fails, the write
  already made is restored.

Only the mapped image changes; the title's files are untouched.

Supported build: the original title executable with BLAKE3
`b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93`. Any other build is
refused because the pattern bytes do not match.

## Build

```powershell
cargo build --release
```

The DLL is written to `target\release\rsg_account.dll`. The toolchain is pinned in
`rust-toolchain.toml`; the MSVC target and linker are required.

`cargo test` runs the pattern, image and patch tests.

## Releases

The workflow in `.github/workflows/release.yml` runs on tags:

```powershell
git tag v0.1.0
git push origin v0.1.0
```

It tests, builds, writes `rsg_account.dll.sha256`, and publishes a GitHub release with
the DLL and the checksum file.

## Scope and limits

- Local and in-memory only: it does not save anything or grant account entitlements.
- It works wherever a DLL can be loaded into the process that maps the supported image;
  a runner's `mods` folder is the usual install. The runner itself is not modified.
- Unsigned. Use at your own risk. Not affiliated with Rockstar Games or skuza.

## Credits

Original PR: [skuza-oss/vodka#582](https://github.com/skuza-oss/vodka/pull/582) — the
reward DLL posted there.

The Rockstar Account Linking Reward unlock was first provided by
[BingYanchi](https://github.com/BingYanchi) as the compiled `rsg_account.dll` in
[skuza-oss/vodka#582](https://github.com/skuza-oss/vodka/pull/582#issuecomment-7854621294).
This repository reimplements the same two writes as a Rust mod with its own image checks
and a CI-built release.

## License

MIT. See [LICENSE](LICENSE).
