# How to set up SUN / SDM on an NXP NTAG 424 DNA

This guide shows how to make an NTAG 424 DNA tag produce a new, signed link
on every tap (Secure Unique NFC, SUN, built on Secure Dynamic Messaging, SDM),
and how a server checks that link. It uses
[NTAG 424 Studio](../README.md) for the tag side, but the steps and the
checks are the same with any tool.

> Use spare tags while you learn. Some settings can never be undone; NTAG 424
> Studio asks you to type a phrase before each of them.

## What you get

A phone taps the tag and opens a URL like this one, different on every tap:

```
https://verify.example.com/t?p=EF963FF7828658A599F3041510671E88&c=94EED9EE65337086
```

- `p` is the **PICCData**: the tag's UID and its read counter, encrypted.
- `c` is the **SDMMAC**: a signature over the link, made with a key that only
  the tag and your server know.

A copied link fails the check, because the counter has already been used.
A forged link fails it too, because nobody else can compute the MAC.

## What you need

- NTAG 424 DNA tags (or 424 DNA TagTamper), new or with known keys.
- A PC/SC NFC reader. The guide was written with an ACS ACR1252.
- A server that checks the links (step 5).

## 1. Choose the keys

The tag has five AES keys, 0 to 4. At delivery all five are all zeros.

| Key | Role in this guide |
|---|---|
| 0 | Application master key: needed to change keys and settings |
| 1 | **SDMMetaRead**: encrypts PICCData (`p`) |
| 2 | **SDMFileRead**: computes the MAC (`c`) and encrypts file data |
| 3, 4 | Not used here |

Set keys 1 and 2 to your own values first. The usual practice is one key per
tag, derived from a master key and the tag's UID (for example
AES-CMAC(master, UID)), so that one leaked tag does not expose the others.
In NTAG 424 Studio: unlock **Key 0** (the factory key is all zeros), then
replace keys 1 and 2. With *Your keys* unlocked they are saved before the tag
is touched.

## 2. Design the URL

Write the link with placeholders where the tag will put its dynamic data:

```
https://verify.example.com/t?p={PICC}&c={MAC}
```

| Placeholder | Length | What the tag writes there |
|---|---|---|
| `{PICC}` | 32 hex chars (AES) | Encrypted UID + read counter (needs a key in SDMMetaRead) |
| `{UID}` | 14 hex chars | Plain UID (SDMMetaRead = E, free) |
| `{CTR}` | 6 hex chars | Plain read counter (SDMMetaRead = E) |
| `{ENC:n}` | n hex chars, n a multiple of 32 | Encrypted part of the file (needs `{MAC}` and the UID and counter) |
| `{TT}` | 2 chars | TagTamper status, on 424 DNA TT only |
| `{MAC}` | 16 hex chars | SDMMAC |

Prefer `{PICC}` to `{UID}` + `{CTR}`: it hides the UID, so taps can't be
linked to each other by third parties. The NDEF file holds 256 bytes, so a
long domain and many placeholders can run out of room; the builder tells you.

In NTAG 424 Studio open **SDM layout**. Type the URL, or insert the
placeholders with their buttons, and choose the keys for MetaRead and
FileRead. The builder computes every offset (PICCData, MAC input, MAC) and
shows the URL preview with each region coloured.

## 3. Write it to the tag

Apply the template to file 02. This writes the NDEF message and sets the file
settings: SDM on, the offsets, and the MetaRead and FileRead keys. In
NTAG 424 Studio this is **Apply SUN template to file 02**.

Leave the access rights open (write free, change with key 0) until you have
tested the tag. Locking comes last, in step 6.

## 4. Test with a phone

Tap the tag with a phone. The browser opens the URL with real values in place
of the placeholders, and `p` and `c` change at every tap. If the phone shows
the placeholders as zeros, SDM is not on, or an offset is wrong.

## 5. Check the link on your server

For `?p=…&c=…`:

1. **Decrypt `p`** with the MetaRead key: AES-128 in CBC mode with a zero IV,
   one 16-byte block. The first byte must be `C7`, which means UID and
   counter are mirrored and the UID is 7 bytes long. Then come the UID
   (7 bytes) and the read counter (3 bytes, least significant byte first).
   If you keep several keys, try them until one gives `C7`.
2. **Derive the session MAC key** from the FileRead key: AES-CMAC(key, SV2),
   where SV2 = `3C C3 00 01 00 80` ‖ UID ‖ counter, padded with zeros to
   16 bytes.
3. **Compute the MAC** with that session key over the MAC input: the bytes of
   the URL from the MAC input offset up to the `c` value. With the default
   offset that is the URL text after the `https://` prefix. Truncate it by
   keeping the odd-indexed bytes (1, 3, 5 … 15), which gives 8 bytes, and
   compare it with `c` in constant time.
4. **Check the counter**: it must be higher than the last counter you
   accepted for that UID. Store it. An equal or lower counter is a replayed
   link.

NTAG 424 Studio has an offline verifier on the same page. Paste a link, pick
the keys (MetaRead · Key n, FileRead · Key n), and it shows each step. NXP's
application note **AN12196** has test vectors for every one of these steps.

## 6. Lock it (optional, irreversible)

Once the tag works you may freeze it. Every one of these steps is permanent:

- file 02 write and change rights to `F` (never), phrase `LOCK FOREVER`;
- Random ID, so the UID is no longer readable without a key, phrase
  `RANDOM UID FOREVER`;
- replacing key 0 with a value you don't keep. After that, no key and no
  setting can ever change again.

## Notes from real chips

- **Read_Sig answers `91 90`**, not `91 00`. This happens both without a
  session and inside a session, and the response MAC then covers return code
  `90` (AN12196 table 30). Accept it, or the originality check fails on every
  real tag.
- **Inside an authenticated session, write files with WriteData** (`8D`).
  The chip refuses ISOUpdateBinary while authenticated.
- **TagTamper chips:** after turning the feature on, read the tag again after
  a new activation (lift it and place it again) before you trust the seal
  status.

## References

- NXP NT4H2421Gx data sheet (NTAG 424 DNA) and NT4H2421Tx (NTAG 424 DNA TT).
- AN12196: *NTAG 424 DNA and NTAG 424 DNA TagTamper features and hints*.
- AN12304 / AN12321: LRP mode.

*Unofficial guide. Not affiliated with NXP Semiconductors. NTAG is a
trademark of NXP B.V.*
