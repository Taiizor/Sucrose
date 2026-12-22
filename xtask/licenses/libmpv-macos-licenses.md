# Licences of the macOS libmpv dylib set

The set Sucrose ships on macOS is the one the IINA project serves from <https://iina.io/dylibs/latest/>, snapshot of
2026-11-13 (`libmpv.2.dylib`, mpv v0.42.0, and the 47 libraries it needs), for the universal, arm64 and x86_64 flavors.
The files are IINA's, unchanged. `cargo xtask mirror-libmpv-macos` refuses a snapshot whose file names are not the 48 of
this table, and puts a copy of this file into every mirror archive as `LICENSES.md`.

The versions are the pins of IINA's build recipe, <https://github.com/iina/deps-buildscripts> at commit
`f158f0b43daee2f90e825373b9cef12a0c84b9dd` (`versions.env`). Each licence below was read on 2026-12-22 from the upstream
project's own licence file or source header, at that version.

| File | Project | Version | Licence (SPDX) | Licence read from |
|---|---|---|---|---|
| `libarchive.13.dylib` | libarchive | 3.8.11 | BSD-2-Clause | https://github.com/libarchive/libarchive/blob/v3.8.11/COPYING (some files BSD-3-Clause or public domain) |
| `libaribcaption.dylib` | libaribcaption | 1.1.2 | MIT | https://github.com/xqq/libaribcaption/blob/v1.1.2/LICENSE |
| `libass.9.dylib` | libass | 0.17.5 | ISC | https://github.com/libass/libass/blob/0.17.5/COPYING |
| `libavcodec.63.dylib` | FFmpeg | 9.0.2 | GPL-3.0-or-later | https://github.com/FFmpeg/FFmpeg/blob/n9.0.2/LICENSE.md |
| `libavdevice.63.dylib` | FFmpeg | 9.0.2 | GPL-3.0-or-later | https://github.com/FFmpeg/FFmpeg/blob/n9.0.2/LICENSE.md |
| `libavfilter.12.dylib` | FFmpeg | 9.0.2 | GPL-3.0-or-later | https://github.com/FFmpeg/FFmpeg/blob/n9.0.2/LICENSE.md |
| `libavformat.63.dylib` | FFmpeg | 9.0.2 | GPL-3.0-or-later | https://github.com/FFmpeg/FFmpeg/blob/n9.0.2/LICENSE.md |
| `libavutil.61.dylib` | FFmpeg | 9.0.2 | GPL-3.0-or-later | https://github.com/FFmpeg/FFmpeg/blob/n9.0.2/LICENSE.md |
| `libbluray.4.dylib` | libbluray | 1.5.0 | LGPL-2.1-or-later | https://code.videolan.org/videolan/libbluray/-/blob/1.5.0/COPYING and the header of src/libbluray/bluray.c |
| `libbrotlicommon.1.dylib` | Brotli (bundled with libjxl) | db24a98 | MIT | https://github.com/google/brotli/blob/db24a98aed38a16de78cc05ca15cdd8dc2a0d92d/LICENSE |
| `libbrotlidec.1.dylib` | Brotli (bundled with libjxl) | db24a98 | MIT | https://github.com/google/brotli/blob/db24a98aed38a16de78cc05ca15cdd8dc2a0d92d/LICENSE |
| `libbrotlienc.1.dylib` | Brotli (bundled with libjxl) | db24a98 | MIT | https://github.com/google/brotli/blob/db24a98aed38a16de78cc05ca15cdd8dc2a0d92d/LICENSE |
| `libbs2b.0.dylib` | libbs2b | 3.1.0 | MIT | COPYING in libbs2b-3.1.0.tar.gz of https://sourceforge.net/projects/bs2b/ |
| `libcrypto.4.dylib` | OpenSSL | 4.1.0 | Apache-2.0 | https://github.com/openssl/openssl/blob/openssl-4.1.0/LICENSE.txt |
| `libdav1d.7.dylib` | dav1d | 1.5.4 | BSD-2-Clause | https://code.videolan.org/videolan/dav1d/-/blob/1.5.4/COPYING |
| `libfontconfig.1.dylib` | Fontconfig | 2.18.3 | HPND-sell-variant | https://gitlab.freedesktop.org/fontconfig/fontconfig/-/blob/2.18.3/COPYING |
| `libfreetype.6.dylib` | FreeType | 2.15.0 | FTL OR GPL-2.0-or-later | https://gitlab.freedesktop.org/freetype/freetype/-/blob/VER-2-15-0/LICENSE.TXT |
| `libfribidi.0.dylib` | GNU FriBidi | 1.0.18 | LGPL-2.1-or-later | https://github.com/fribidi/fribidi/blob/v1.0.18/lib/fribidi.c (file header) |
| `libharfbuzz.0.dylib` | HarfBuzz | 15.1.0 | MIT-Modern-Variant | https://github.com/harfbuzz/harfbuzz/blob/15.1.0/COPYING |
| `libjpeg.62.dylib` | libjpeg-turbo | 3.2.1 | IJG AND BSD-3-Clause AND Zlib | https://github.com/libjpeg-turbo/libjpeg-turbo/blob/3.2.1/LICENSE.md |
| `libjxl_cms.0.13.dylib` | libjxl | 0.13.0 | BSD-3-Clause | https://github.com/libjxl/libjxl/blob/v0.13.0/LICENSE |
| `libjxl_threads.0.13.dylib` | libjxl | 0.13.0 | BSD-3-Clause | https://github.com/libjxl/libjxl/blob/v0.13.0/LICENSE |
| `libjxl.0.13.dylib` | libjxl | 0.13.0 | BSD-3-Clause | https://github.com/libjxl/libjxl/blob/v0.13.0/LICENSE |
| `liblcms2.2.dylib` | Little CMS | 2.20 | MIT | https://github.com/mm2/Little-CMS/blob/lcms2.20/LICENSE |
| `libluajit-5.1.2.dylib` | LuaJIT | commit 8e6520a | MIT | https://github.com/LuaJIT/LuaJIT/blob/8e6520a7aecd0517e792b359afbbfd7274791f5f/COPYRIGHT |
| `liblz4.1.dylib` | LZ4 | 1.11.1 | BSD-2-Clause | https://github.com/lz4/lz4/blob/v1.11.1/lib/LICENSE |
| `libmpv.2.dylib` | mpv | 0.42.0 | GPL-2.0-or-later | https://github.com/mpv-player/mpv/blob/v0.42.0/Copyright |
| `libmujs.dylib` | MuJS | 1.3.11 | ISC | https://codeberg.org/ccxvii/mujs/src/tag/1.3.11/COPYING |
| `libogg.0.dylib` | libogg | 1.3.6 | BSD-3-Clause | https://github.com/xiph/ogg/blob/v1.3.6/COPYING |
| `libplacebo.387.dylib` | libplacebo | 7.387.0 | LGPL-2.1-or-later | https://github.com/haasn/libplacebo/blob/v7.387.0/LICENSE and the License section of README.md |
| `librubberband.3.dylib` | Rubber Band | 4.0.0 | GPL-2.0-or-later | https://github.com/breakfastquay/rubberband/blob/v4.0.0/COPYING and README.md |
| `libsharpyuv.0.dylib` | libwebp | 1.6.0 | BSD-3-Clause | https://github.com/webmproject/libwebp/blob/v1.6.0/COPYING |
| `libsoxr.0.dylib` | SoX Resampler | 0.1.3 | LGPL-2.1-or-later | LICENCE in soxr-0.1.3-Source.tar.xz of https://sourceforge.net/projects/soxr/ |
| `libspeex.1.dylib` | Speex | 1.2.1 | BSD-3-Clause | https://github.com/xiph/speex/blob/Speex-1.2.1/COPYING |
| `libssh.4.dylib` | libssh | 0.12.2 | LGPL-2.1-or-later | https://gitlab.com/libssh/libssh-mirror/-/blob/libssh-0.12.2/COPYING and the header of src/session.c |
| `libssl.4.dylib` | OpenSSL | 4.1.0 | Apache-2.0 | https://github.com/openssl/openssl/blob/openssl-4.1.0/LICENSE.txt |
| `libSvtAv1Enc.4.dylib` | SVT-AV1 | 4.3.0 | BSD-3-Clause-Clear | https://gitlab.com/AOMediaCodec/SVT-AV1/-/blob/v4.3.0/LICENSE.md |
| `libswresample.7.dylib` | FFmpeg | 9.0.2 | GPL-3.0-or-later | https://github.com/FFmpeg/FFmpeg/blob/n9.0.2/LICENSE.md |
| `libswscale.10.dylib` | FFmpeg | 9.0.2 | GPL-3.0-or-later | https://github.com/FFmpeg/FFmpeg/blob/n9.0.2/LICENSE.md |
| `libuchardet.0.dylib` | uchardet | 0.0.8 | MPL-1.1 OR GPL-2.0-or-later OR LGPL-2.1-or-later | https://gitlab.freedesktop.org/uchardet/uchardet/-/blob/v0.0.8/src/uchardet.cpp (file header) |
| `libudfread.3.dylib` | libudfread | 1.2.0 | LGPL-2.1-or-later | https://code.videolan.org/videolan/libudfread/-/blob/1.2.0/src/udfread.c (file header) |
| `libunibreak.8.dylib` | libunibreak | 8.0 | Zlib | https://github.com/adah1972/libunibreak/blob/libunibreak_8_0/LICENCE |
| `libvorbis.0.dylib` | libvorbis | 1.3.7 | BSD-3-Clause | https://github.com/xiph/vorbis/blob/v1.3.7/COPYING |
| `libvorbisenc.2.dylib` | libvorbis | 1.3.7 | BSD-3-Clause | https://github.com/xiph/vorbis/blob/v1.3.7/COPYING |
| `libwebp.7.dylib` | libwebp | 1.6.0 | BSD-3-Clause | https://github.com/webmproject/libwebp/blob/v1.6.0/COPYING |
| `libwebpmux.3.dylib` | libwebp | 1.6.0 | BSD-3-Clause | https://github.com/webmproject/libwebp/blob/v1.6.0/COPYING |
| `libzimg.2.dylib` | zimg | 3.0.6 | WTFPL | https://github.com/sekrit-twc/zimg/blob/release-3.0.6/COPYING |
| `libzstd.1.dylib` | Zstandard | 1.5.7 | BSD-3-Clause OR GPL-2.0-only | https://github.com/facebook/zstd/blob/v1.5.7/LICENSE |

## The combination

The recipe configures FFmpeg with `--enable-gpl --enable-version3`, so the seven FFmpeg libraries are GPL-3.0-or-later.
libmpv is built with mpv's GPL code (GPL-2.0-or-later), Rubber Band is GPL-2.0-or-later and OpenSSL is Apache-2.0, which
is compatible with version 3 of the GPL. The set is therefore shipped under **GPL-3.0-or-later**, which is compatible with
Sucrose's GPL-3.0-only (the stance of D-028 for the Windows libmpv). Where a library offers a choice (FreeType, uchardet,
Zstandard), any of its licences that fits that combination applies.

## What was not checked

- [ASSUMED] Code of other projects that is compiled into one of these files is covered by that file's licence or by one
  compatible with the combination. Only the libraries libjxl bundles were looked at: Highway (Apache-2.0 or BSD-3-Clause)
  is compiled into `libjxl`, and Brotli and Little CMS ship as the files above. No other source tree was audited.
- [ASSUMED] The files were built from the recipe commit named above. IINA publishes no tag, version or checksum for them:
  the commit is the last one of the recipe before the files' date (2026-11-13). The version strings inside mpv, FFmpeg
  (with its configure line), OpenSSL, libssh, libarchive, dav1d, HarfBuzz, SVT-AV1, Zstandard, libvorbis, libplacebo and
  libjpeg-turbo match its `versions.env`; the other libraries carry no version string that was looked up.
