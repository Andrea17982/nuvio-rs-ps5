# Building Nuvio RS

You need [Docker](https://www.docker.com) and Python 3.9 or newer, and about 10 GB of free space.

```
python build.py images     # the build tools, once
python build.py helpers    # the two helper programs
python build.py app        # the app itself
python build.py test       # tests on the PC, pictures of every screen in previews/
python tools/make_release.py 0.14.8
```

The finished app is `pkg/PPSA98787`; the zip lands in `dist/`.

The app only installs updates that are signed. Your own build carries this project's public key in
`streambuf/update_key.h`; to ship updates for a fork, put your own key there and change the address in
`streambuf/update.h`. `tools/sign_release.py` signs a zip.

## The Nuvio key

Signing in needs the public key that the official Nuvio app sends to its server. It identifies the app, not a
person, but it is Nuvio's, so it is not in this repository. Put it in `src/nuvio_public_key.txt` (one line).
Without it everything works except signing in. The file is ignored by git.

## How it fits together

```
 Nuvio RS (src/, pkg/)  --127.0.0.1:8787-->  ps5-streambuf   https, add-ons, films, USB drives
                        --127.0.0.1:8788-->  ps5-usenet      search and play from Usenet
                        --127.0.0.1:9021-->  ELF loader      starts the two helpers
```

The app itself never talks to the internet; the helpers do.

| Where | What |
|---|---|
| `src/main.rs` | Start, main loop, what buttons do |
| `src/app.rs` | Screens and moving between them |
| `src/gfx.rs`, `src/motion.rs`, `src/theme.rs` | Drawing |
| `src/addons.rs`, `src/feed.rs`, `src/streams.rs` | Add-ons, rows, sources |
| `src/account.rs`, `src/share.rs`, `src/progress.rs` | Nuvio account, library, Continue Watching |
| `src/debrid.rs`, `src/usenet_cfg.rs`, `src/files.rs`, `src/trailer.rs` | TorBox, Usenet, USB, trailers |
| `pkg/nuvio_engine.c` and `pkg/*.inc` | The player |
| `pkg/evo-ref` | Decoder and graphics code from EVO Player |
| `streambuf/`, `usenet/` | The helpers |
| `host-check/` | Tests and screen pictures on a PC |
| `art/` | The script that draws the pictures |

## Things that break easily

- `src/` is `no_std`. `f32::round()` and `str::to_string()` pass the PC tests but fail the PS5 build.
- `PadData` in `src/ps5_io.rs` has to stay 256 bytes.
- The helpers need Mbed TLS with threading switched on, as in their `build.sh`.
- Keep `-DEVO_AGC_HAVE_VIDEO_PIPES=1`.

## Pictures

`art/make_art.py` draws the two pictures. The PS5 wants them as `.dds` too, made with Microsoft's
[texconv](https://github.com/microsoft/DirectXTex/releases):

```
python art/make_art.py 3840 out
texconv -f BC7_UNORM -dx10 -m 1 -y -o pkg/PPSA98787/sce_sys out/pic0.png out/pic1.png
```
