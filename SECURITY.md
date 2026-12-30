# Security / Безпека

**Please do not open a public issue for a vulnerability.** Use [Report a vulnerability](https://github.com/bygatodev/WinTweakOptimizer/security/advisories/new) instead: only the author sees it. Describe the version and the steps. Fixes go into the latest version only.

**Будь ласка, не пишіть про вразливість у відкритих зверненнях.** Скористайтеся [закритим повідомленням](https://github.com/bygatodev/WinTweakOptimizer/security/advisories/new): його бачить лише автор. Вкажіть версію та кроки. Виправлення виходять лише для останньої версії.

## What it protects against

- A fake update: an installer, downloaded or opened with "Update from a file", is checked against an Ed25519 signature, older versions are refused
- Another program swapping its files: data and the copy used by scheduled tasks live in a folder that only administrators can write to
- A crafted `.wtsave` file: every value is checked against a list of allowed settings, risky ones are never selected by default
- Links planted in a folder: cleaning and taking ownership do not follow them
- Hostile environment variables and DLLs next to the program

- Wiping the wrong drive: the Windows, boot, program and documents drives are refused, any other needs its name typed in, and the drive is identified again right before writing

## What it does not protect against

- Programs already running with administrator rights
- Settings you turn on yourself that lower protection. They are in a separate group and are marked
- What is inside the programs you install through winget
